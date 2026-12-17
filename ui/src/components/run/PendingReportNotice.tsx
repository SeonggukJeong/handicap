import type { WorkerRef } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { workerNames } from "../workerHealth/format";
import { Callout } from "../ui/Callout";

/** 중단·실패한 run의 리포트 위 안내 — 마지막 보고를 받는 중이거나, 다 온 값을 읽지 못했음. */
export function PendingReportNotice({
  failed,
  workers,
}: {
  failed: boolean;
  workers: WorkerRef[];
}) {
  let body;
  if (failed) {
    body = <p>{ko.runDetail.pendingReportFailed}</p>;
  } else if (workers.length > 0) {
    body = (
      <>
        <p>
          <span className="font-semibold">{ko.runDetail.pendingReportHead(workers.length)}</span>
          {" — "}
          {workerNames(workers)}
        </p>
        <p className="mt-1">{ko.runDetail.pendingReportSub}</p>
      </>
    );
  } else {
    body = <p className="font-semibold">{ko.runDetail.pendingReportReading}</p>;
  }
  return (
    <Callout
      variant={failed ? "warn" : "info"}
      role="status"
      className="mb-4 [overflow-wrap:anywhere] [word-break:keep-all]"
    >
      {body}
    </Callout>
  );
}
