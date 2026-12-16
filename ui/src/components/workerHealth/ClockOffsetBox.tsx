// 리포트 「부하기 상태」 절 맨 아래 — 부하기 PC별 시계 차이(기본 접힘).
import { ko } from "../../i18n/ko";
import type { ClockBox } from "./clockView";
import {
  CLOCK_ERR,
  CLOCK_HINT,
  CLOCK_REC_OFF,
  CLOCK_REC_ON,
  CLOCK_REC_TD,
  CLOCK_REC_TH,
  CLOCK_TD,
  CLOCK_UNKNOWN,
  DETAILS,
  NOTE_TEXT,
  SUMMARY,
  SUMMARY_SUB,
  SUMMARY_SUB_WARN,
  TD,
  TH,
} from "./styles";

const t = ko.workerHealth;

export function ClockOffsetBox({ box }: { box: ClockBox }) {
  return (
    <div className="mt-2">
      <details className={DETAILS}>
        <summary className={SUMMARY}>
          {t.clockTitle}
          <span className={box.warn ? SUMMARY_SUB_WARN : SUMMARY_SUB}>{box.summary}</span>
        </summary>
        <div className="flex flex-col gap-2.5 px-3 pb-3">
          <p className={NOTE_TEXT}>{t.clockNote}</p>
          {box.corrected && <p className={NOTE_TEXT}>{t.clockNoteRecorded}</p>}
          {box.warn && (
            <p className={CLOCK_HINT}>{box.corrected ? t.clockWarnRecorded : t.clockWarn}</p>
          )}
          <div className="overflow-x-auto">
            <table className="w-full border-collapse text-[13px]">
              <thead>
                <tr>
                  <th className={TH}>{t.colWorker}</th>
                  <th className={TH}>{t.clockColValue}</th>
                  <th className={CLOCK_REC_TH}>{t.clockColRecord}</th>
                </tr>
              </thead>
              <tbody>
                {box.rows.map((r) => (
                  <tr key={r.label}>
                    <td className={TD}>
                      <span
                        className="block max-w-[120px] truncate sm:max-w-[220px]"
                        title={r.label}
                      >
                        {r.label}
                      </span>
                    </td>
                    <td className={CLOCK_TD}>
                      {r.offset !== null ? (
                        <>
                          <span className="whitespace-nowrap">{r.offset}</span>
                          {r.err !== null && (
                            <>
                              {" "}
                              <span className={`whitespace-nowrap ${CLOCK_ERR}`}>{r.err}</span>
                            </>
                          )}
                        </>
                      ) : (
                        <span className={CLOCK_UNKNOWN}>
                          {r.unknown === "old" ? t.clockUnknown : t.clockUnmeasured}
                        </span>
                      )}
                    </td>
                    <td className={CLOCK_REC_TD}>
                      <span className={r.recorded ? CLOCK_REC_ON : CLOCK_REC_OFF}>
                        {r.recorded ? t.clockRecorded : t.clockNotRecorded}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </details>
    </div>
  );
}
