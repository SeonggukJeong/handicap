import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import {
  useDeleteJenniferConnection,
  useJenniferConnection,
  useJenniferDomains,
  usePutJenniferConnection,
} from "../../api/hooks";
import { Button } from "../Button";
import { Badge } from "../ui/Badge";
import { Callout } from "../ui/Callout";
import { Input } from "../ui/Input";
import type { JenniferConnection } from "../../api/jennifer";
import { ko } from "../../i18n/ko";

const POLL_MIN = 5;
const POLL_MAX = 60;
const CORES_MIN = 1;
const CORES_MAX = 1024;
const GREEN_BADGE =
  "inline-flex items-center rounded border border-green-200 bg-green-50 px-1.5 py-0.5 text-xs text-green-700";

type Drafts = { url?: string; cores?: string; poll?: string };
type CheckResult = { kind: "ok"; count: number } | { kind: "error"; reason: string };

function inRange(text: string, min: number, max: number): boolean {
  const n = Number(text);
  return text.trim() !== "" && Number.isInteger(n) && n >= min && n <= max;
}

function registeredOf(
  c: JenniferConnection | undefined,
): Extract<JenniferConnection, { registered: true }> | null {
  if (c !== undefined && c.registered) return c;
  return null;
}

function Row({ children }: { children: ReactNode }) {
  return (
    <li className="flex flex-col gap-1 py-4 border-b border-slate-100 last:border-0">{children}</li>
  );
}

export function JenniferConnectionSection() {
  const conn = useJenniferConnection();
  const putM = usePutJenniferConnection();
  const delM = useDeleteJenniferConnection();
  const domainsQ = useJenniferDomains(false);
  const ids = useId();

  const [open, setOpen] = useState(false);
  const [drafts, setDrafts] = useState<Drafts>({});
  const [tokenEditing, setTokenEditing] = useState(false);
  const [token, setToken] = useState("");
  const [tokenError, setTokenError] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [check, setCheck] = useState<CheckResult | null>(null);
  const [checking, setChecking] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const removeRef = useRef<HTMLButtonElement>(null);
  const confirmRef = useRef<HTMLDivElement>(null);
  const focusAfter = useRef<"confirm" | "remove" | null>(null);

  useEffect(() => {
    if (focusAfter.current === "confirm") confirmRef.current?.querySelector("button")?.focus();
    if (focusAfter.current === "remove") removeRef.current?.focus();
    focusAfter.current = null;
  }, [confirmRemove]);

  const data = conn.data;
  const registered = data?.registered === true;
  const server = registeredOf(data);

  const url = drafts.url ?? server?.base_url ?? "";
  const cores = drafts.cores ?? (server?.node_cores != null ? String(server.node_cores) : "");
  const poll = drafts.poll ?? String(server?.poll_seconds ?? POLL_MIN);

  const urlChanged = server !== null && url.trim() !== server.base_url;
  const tokenRequired = !registered || urlChanged;
  const tokenShown = tokenRequired || tokenEditing;

  const coresInvalid = cores.trim() !== "" && !inRange(cores, CORES_MIN, CORES_MAX);
  const pollInvalid = !inRange(poll, POLL_MIN, POLL_MAX);
  const dirty =
    server !== null &&
    (urlChanged ||
      cores !== (server.node_cores != null ? String(server.node_cores) : "") ||
      poll !== String(server.poll_seconds) ||
      (tokenShown && token !== ""));

  const edit = (patch: Drafts) => {
    if (
      patch.url !== undefined &&
      server !== null &&
      !tokenEditing &&
      patch.url.trim() === server.base_url
    ) {
      setToken("");
      setTokenError(false);
    }
    setDrafts((d) => ({ ...d, ...patch }));
    setCheck(null);
    setSaveError(null);
  };

  const resetForm = () => {
    setDrafts({});
    setToken("");
    setTokenEditing(false);
    setTokenError(false);
    setCheck(null);
  };

  const onSave = () => {
    if (tokenRequired && token.trim() === "") {
      setTokenError(true);
      return;
    }
    setTokenError(false);
    setSaveError(null);
    const withToken = tokenShown && token !== "";
    putM.mutate(
      {
        base_url: url.trim(),
        ...(withToken ? { token } : {}),
        node_cores: cores.trim() === "" ? null : Number(cores),
        poll_seconds: Number(poll),
      },
      {
        onSuccess: resetForm,
        onError: (e: Error) => setSaveError(e.message),
        onSettled: () => putM.reset(),
      },
    );
  };

  const onCheck = async () => {
    setChecking(true);
    setCheck(null);
    const r = await domainsQ.refetch();
    setChecking(false);
    if (r.error) setCheck({ kind: "error", reason: r.error.message });
    else if (r.data) setCheck({ kind: "ok", count: r.data.length });
  };

  const onRemove = () => {
    delM.mutate(undefined, {
      onSuccess: () => {
        resetForm();
        setConfirmRemove(false);
      },
      onError: (e: Error) => {
        focusAfter.current = "remove";
        setConfirmRemove(false);
        setSaveError(e.message);
      },
    });
  };

  const urlId = `${ids}-url`;
  const tokenId = `${ids}-token`;
  const tokenErrId = `${ids}-token-err`;
  const coresId = `${ids}-cores`;
  const coresRangeId = `${ids}-cores-range`;
  const pollId = `${ids}-poll`;
  const pollRangeId = `${ids}-poll-range`;
  const bodyId = `${ids}-body`;
  const busy = putM.isPending || delM.isPending;

  return (
    <div className="border border-slate-200 rounded-md bg-white">
      <div
        onClick={() => setOpen((o) => !o)}
        className={`flex cursor-pointer flex-wrap items-center gap-x-2 px-4 ${open ? "border-b border-slate-100" : ""}`}
      >
        <button
          type="button"
          aria-expanded={open}
          aria-controls={open && data ? bodyId : undefined}
          className="inline-flex items-center gap-2 py-2.5 text-sm font-semibold text-slate-700"
        >
          <span aria-hidden="true" className="font-normal text-slate-500">
            {open ? "▾" : "▸"}
          </span>
          {ko.jennifer.settingsTitle}
        </button>
        {registered && <span className={GREEN_BADGE}>{ko.jennifer.registered}</span>}
        {data && (
          <span className="text-xs font-normal text-slate-500">
            {registered ? ko.jennifer.settingsHint : ko.jennifer.notRegistered}
          </span>
        )}
      </div>
      {conn.error && (
        <p role="alert" className="px-4 pb-2 text-xs text-red-600">
          {ko.common.failedToLoad((conn.error as Error).message)}
        </p>
      )}
      {open && data && (
        <div id={bodyId} className="px-4 pb-3">
          <ul>
            <Row>
              <label htmlFor={urlId} className="text-sm font-medium text-slate-800">
                {ko.jennifer.urlLabel}
              </label>
              <p className="text-xs text-slate-500">{ko.jennifer.urlDesc}</p>
              <div className="mt-1">
                <Input
                  id={urlId}
                  type="text"
                  value={url}
                  onChange={(e) => edit({ url: e.target.value })}
                />
              </div>
            </Row>
            <Row>
              <label
                htmlFor={tokenShown ? tokenId : undefined}
                className="text-sm font-medium text-slate-800"
              >
                {ko.jennifer.tokenLabel}
              </label>
              <p className="text-xs text-slate-500">{ko.jennifer.tokenDesc}</p>
              {tokenShown ? (
                <div className="mt-1 max-w-md">
                  <Input
                    id={tokenId}
                    type="password"
                    autoComplete="new-password"
                    value={token}
                    placeholder={ko.jennifer.tokenPlaceholder}
                    aria-invalid={tokenError ? true : undefined}
                    aria-describedby={tokenError ? tokenErrId : undefined}
                    onChange={(e) => {
                      setToken(e.target.value);
                      setTokenError(false);
                      setCheck(null);
                    }}
                  />
                </div>
              ) : (
                <div className="mt-1 flex items-center gap-2">
                  <span className={GREEN_BADGE}>{ko.jennifer.tokenSaved}</span>
                  <button
                    type="button"
                    onClick={() => setTokenEditing(true)}
                    className="text-xs text-accent-600 underline"
                  >
                    {ko.jennifer.tokenChange}
                  </button>
                </div>
              )}
              {tokenError && (
                <p id={tokenErrId} role="alert" className="text-xs text-red-600">
                  {ko.jennifer.tokenRequired}
                </p>
              )}
            </Row>
            <Row>
              <div className="flex items-center gap-1">
                <label htmlFor={coresId} className="text-sm font-medium text-slate-800">
                  {ko.jennifer.coresLabel}
                </label>
                <Badge tone="neutral" weight="medium">
                  {ko.common.optional}
                </Badge>
              </div>
              <p className="text-xs text-slate-500">{ko.jennifer.coresDesc}</p>
              <div className="mt-1 flex items-center gap-2">
                <div className="w-24">
                  <Input
                    id={coresId}
                    type="number"
                    numeric
                    min={CORES_MIN}
                    max={CORES_MAX}
                    value={cores}
                    aria-invalid={coresInvalid ? true : undefined}
                    aria-describedby={coresRangeId}
                    onChange={(e) => edit({ cores: e.target.value })}
                  />
                </div>
                <span className="text-xs text-slate-500">{ko.jennifer.coresUnit}</span>
              </div>
              <div className="mt-0.5 flex items-center gap-3">
                <span id={coresRangeId} className="text-xs text-slate-400">
                  {ko.jennifer.coresRange}
                </span>
                {coresInvalid && (
                  <span role="alert" className="text-xs text-red-600">
                    {ko.opsSettings.outOfRange}
                  </span>
                )}
              </div>
            </Row>
            <Row>
              <label htmlFor={pollId} className="text-sm font-medium text-slate-800">
                {ko.jennifer.pollLabel}
              </label>
              <p className="text-xs text-slate-500">{ko.jennifer.pollDesc}</p>
              <div className="mt-1 flex items-center gap-2">
                <div className="w-24">
                  <Input
                    id={pollId}
                    type="number"
                    numeric
                    min={POLL_MIN}
                    max={POLL_MAX}
                    value={poll}
                    aria-invalid={pollInvalid ? true : undefined}
                    aria-describedby={pollRangeId}
                    onChange={(e) => edit({ poll: e.target.value })}
                  />
                </div>
                <span className="text-xs text-slate-500">{ko.jennifer.pollUnit}</span>
              </div>
              <div className="mt-0.5 flex items-center gap-3">
                <span id={pollRangeId} className="text-xs text-slate-400">
                  {ko.jennifer.pollRange}
                </span>
                {pollInvalid && (
                  <span role="alert" className="text-xs text-red-600">
                    {ko.opsSettings.outOfRange}
                  </span>
                )}
              </div>
            </Row>
          </ul>
          {check?.kind === "ok" && (
            <div
              role="status"
              className="mt-2 rounded-md border border-green-200 bg-green-50 p-2 text-sm text-green-900"
            >
              {ko.jennifer.checkOk(check.count)}
            </div>
          )}
          {check?.kind === "error" && (
            <Callout variant="error" role="alert" className="mt-2">
              {ko.jennifer.checkFailed(check.reason)}
            </Callout>
          )}
          {saveError && (
            <Callout variant="error" role="alert" className="mt-2">
              {saveError}
            </Callout>
          )}
          <div className="flex flex-wrap items-center gap-2 pt-3">
            {registered &&
              (dirty ? (
                <span className="text-xs text-slate-500">{ko.jennifer.checkNeedsSave}</span>
              ) : (
                <Button
                  variant="secondary"
                  size="sm"
                  type="button"
                  disabled={checking || busy}
                  onClick={() => void onCheck()}
                >
                  {ko.jennifer.check}
                </Button>
              ))}
            <Button
              variant="primary"
              size="sm"
              type="button"
              disabled={coresInvalid || pollInvalid || busy}
              onClick={onSave}
            >
              {putM.isPending ? ko.common.saving : ko.jennifer.save}
            </Button>
            <span className="grow" />
            {registered && !confirmRemove && (
              <button
                ref={removeRef}
                type="button"
                disabled={busy}
                onClick={() => {
                  focusAfter.current = "confirm";
                  setConfirmRemove(true);
                }}
                className="inline-flex items-center justify-center rounded-md border border-red-200 bg-white px-3 py-1.5 text-sm font-medium text-red-600 transition-colors hover:bg-red-50 disabled:opacity-50"
              >
                {ko.jennifer.remove}
              </button>
            )}
          </div>
          {registered && confirmRemove && (
            <div
              ref={confirmRef}
              role="group"
              aria-label={ko.jennifer.remove}
              className="mt-3 flex flex-wrap items-center gap-3 rounded-md border border-red-200 bg-red-50 p-3 text-sm text-red-700"
            >
              <span>{ko.jennifer.removeConfirm}</span>
              <Button variant="danger" size="sm" type="button" disabled={busy} onClick={onRemove}>
                {ko.jennifer.removeYes}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                type="button"
                onClick={() => {
                  focusAfter.current = "remove";
                  setConfirmRemove(false);
                }}
              >
                {ko.common.cancel}
              </Button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
