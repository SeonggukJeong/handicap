import { useId, useRef, useState } from "react";
import { Modal } from "../Modal";
import { ko } from "../../i18n/ko";
import { usePatchPoolWorker, usePoolWorkers } from "../../api/hooks";
import type { Profile } from "../../api/schemas";
import type { PoolWorkerSummary } from "../../api/pool";
import { capacityMode, reduceProfileToCapacity, type CapacityConflict } from "./capacityConflict";

const MAX_CAP = 1_000_000;
const g = ko.capacityGuard;

type Props = {
  conflict: CapacityConflict | null;
  pending: boolean;
  onReduce: (p: Profile) => void;
  onForce: (p: Profile) => void;
  onRetry: (p: Profile) => void;
  onCancel: () => void;
  restoreFocusTo?: () => HTMLElement | null;
};

/** 풀 용량 409 팝업. run을 만들지 않고 콜백으로 진입 길에 맡긴다. */
export function CapacityConflictDialog(props: Props) {
  if (props.conflict === null) return null;
  return <Body {...props} conflict={props.conflict} />;
}

/** 서버가 센 현재 용량(0은 1로 센다). */
function serverCapacity(w: PoolWorkerSummary): number {
  return Math.max(w.capacity_override ?? w.capacity_vus, 1);
}

/** 칸 값 → 1..=1,000,000 정수면 그 수, 아니면 null. */
function parseCap(s: string): number | null {
  if (!/^\d+$/.test(s.trim())) return null;
  const n = Number(s.trim());
  return n >= 1 && n <= MAX_CAP ? n : null;
}

function Body({
  conflict,
  pending,
  onReduce,
  onForce,
  onRetry,
  onCancel,
  restoreFocusTo,
}: Props & { conflict: CapacityConflict }) {
  const mode = capacityMode(conflict.profile);
  const { achievable, requested, workerCount } = conflict;
  const uid = useId();
  const list = usePoolWorkers();
  const patch = usePatchPoolWorker();
  const [values, setValues] = useState<Record<string, string>>({});
  const [patching, setPatching] = useState(false);
  const [patchError, setPatchError] = useState<string | null>(null);
  const initial = useRef<Record<string, string>>({});

  const idle = (list.data?.workers ?? [])
    .filter((w) => !w.busy && !w.drained)
    .sort((a, b) => (a.worker_id < b.worker_id ? -1 : a.worker_id > b.worker_id ? 1 : 0));

  // 처음 보이는 부하기만 서버 값으로 채운다(멱등 — 렌더가 반복돼도 같다). 재조회가 입력을 지우지 않게.
  for (const w of idle) {
    if (!(w.worker_id in initial.current)) initial.current[w.worker_id] = String(serverCapacity(w));
  }
  const valueOf = (w: PoolWorkerSummary) =>
    values[w.worker_id] ?? initial.current[w.worker_id] ?? "";

  const hostCount = new Map<string, number>();
  for (const w of idle) hostCount.set(w.hostname, (hostCount.get(w.hostname) ?? 0) + 1);
  // 부하기 이름의 조각 — 화면 글자와 입력 칸 aria-label이 같은 조각에서 나와 어긋나지 않는다.
  const namePieces = (w: PoolWorkerSummary) => ({
    host: w.hostname,
    label: w.label ? ` · ${w.label}` : "",
    suffix: (hostCount.get(w.hostname) ?? 0) > 1 ? ` (${w.worker_id})` : "",
  });
  const nameOf = (w: PoolWorkerSummary) => {
    const p = namePieces(w);
    return `${p.host}${p.label}${p.suffix}`;
  };
  const errId = (w: PoolWorkerSummary) => `${uid}-err-${w.worker_id}`;

  const parsed = idle.map((w) => ({ w, n: parseCap(valueOf(w)) }));
  const anyInvalid = parsed.some((x) => x.n === null);
  const sum = anyInvalid ? null : parsed.reduce((acc, x) => acc + (x.n ?? 0), 0);
  const changed = parsed.filter((x) => x.n !== null && x.n !== serverCapacity(x.w));
  const busy = pending || patching;

  async function raise() {
    setPatching(true);
    setPatchError(null);
    try {
      for (const { w, n } of changed) {
        await patch.mutateAsync({ id: w.worker_id, body: { capacity_override: n } });
      }
    } catch (e) {
      setPatchError(ko.workers.actionError(e instanceof Error ? e.message : String(e)));
      setPatching(false);
      return;
    }
    setPatching(false);
    onRetry(conflict.profile);
  }

  const cardBase =
    "block w-full rounded-lg border px-3 py-2.5 text-left disabled:cursor-not-allowed disabled:opacity-60";

  return (
    <Modal
      open
      onClose={onCancel}
      title={g.dialogTitle}
      size="md"
      dismissible={!busy}
      restoreFocusTo={restoreFocusTo}
    >
      <p className="mb-3 text-sm text-slate-800">
        {g.body(mode, requested, achievable, workerCount)}
        <br />
        <span className="text-xs text-slate-600">{g.note}</span>
      </p>
      <button
        type="button"
        disabled={busy}
        onClick={() => onReduce(reduceProfileToCapacity(conflict.profile, achievable, requested))}
        className={`${cardBase} mb-2 border-[#a5b4fc] bg-[#eef2ff] hover:border-indigo-500`}
      >
        <b className="block text-sm text-indigo-800">
          {g.reduceTitle(mode, achievable)}{" "}
          <span className="ml-1.5 text-[11px] font-semibold text-indigo-600">
            {g.recommendedTag}
          </span>
        </b>
        <span className="mt-0.5 block text-xs text-slate-600">{g.reduceDesc(mode)}</span>
      </button>
      <button
        type="button"
        disabled={busy}
        onClick={() => onForce(conflict.profile)}
        className={`${cardBase} mb-3 border-slate-300 bg-white hover:border-slate-400`}
      >
        <b className="block text-sm text-slate-900">{g.forceTitle(mode, requested)}</b>
        <span className="mt-0.5 block text-xs text-slate-600">{g.forceDesc}</span>
      </button>

      <div className="mb-3 border-t border-slate-200 pt-3">
        <b className="text-[13px] text-slate-900">{g.raiseTitle}</b>
        <p className="mb-2 mt-0.5 text-xs text-slate-600">{g.raiseGuide(requested)}</p>
        {list.data === undefined && list.isError ? (
          <p className="text-xs text-slate-600">{g.listError}</p>
        ) : list.data === undefined ? null : idle.length === 0 ? (
          <p className="text-xs text-slate-600">{g.noIdle}</p>
        ) : (
          <>
            <table className="w-full border-collapse text-[13px]">
              <thead>
                <tr className="text-xs text-slate-500">
                  <th scope="col" className="py-0.5 text-left font-normal">
                    {g.colWorker}
                  </th>
                  <th scope="col" className="whitespace-nowrap py-0.5 pl-2 text-right font-normal">
                    {g.colCapacity}
                  </th>
                </tr>
              </thead>
              <tbody>
                {parsed.map(({ w, n }) => (
                  <tr key={w.worker_id}>
                    <td className="py-1 align-top [overflow-wrap:anywhere]">
                      {namePieces(w).host}
                      {w.label && <span className="text-slate-500">{namePieces(w).label}</span>}
                      {namePieces(w).suffix}
                      {!w.stable && (
                        <span className="ml-1 text-[11px] text-amber-700">
                          {ko.workers.ephemeralBadge}
                        </span>
                      )}
                    </td>
                    <td className="whitespace-nowrap py-1 pl-2 text-right">
                      <input
                        type="number"
                        inputMode="numeric"
                        aria-label={g.capacityInputAria(nameOf(w))}
                        aria-invalid={n === null ? true : undefined}
                        aria-describedby={n === null ? errId(w) : undefined}
                        value={valueOf(w)}
                        disabled={busy}
                        onChange={(e) =>
                          setValues((v) => ({ ...v, [w.worker_id]: e.target.value }))
                        }
                        className={`w-[90px] rounded-md border px-1.5 py-0.5 text-right focus:border-indigo-500 focus:outline-none focus:ring-2 focus:ring-indigo-100 disabled:bg-slate-50 ${n === null ? "border-red-400" : "border-slate-300"}`}
                      />
                      {n === null && (
                        <div id={errId(w)} className="text-[11px] text-red-600">
                          {g.outOfRange}
                        </div>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {idle.some((w) => !w.stable) && (
              <p className="mt-1 text-[11px] text-amber-700">{ko.workers.ephemeralHint}</p>
            )}
            <p className="my-2 text-xs text-slate-700">{g.sumAfter(sum)}</p>
            <button
              type="button"
              disabled={busy || anyInvalid || changed.length === 0}
              onClick={() => void raise()}
              className="rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {g.raiseButton}
            </button>
            {patchError !== null && (
              <p role="alert" className="mt-1 text-xs text-red-600">
                {patchError}
              </p>
            )}
            <p className="mt-1.5 text-xs text-slate-600">{g.persistNote}</p>
          </>
        )}
      </div>
      <div className="flex justify-end">
        <button
          type="button"
          disabled={busy}
          onClick={onCancel}
          className="rounded-md px-3 py-1.5 text-sm text-slate-600 hover:bg-slate-100 disabled:opacity-50"
        >
          {g.cancel}
        </button>
      </div>
    </Modal>
  );
}
