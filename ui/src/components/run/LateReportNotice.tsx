import type { WorkerRef } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { workerNames } from "../workerHealth/format";
import { Callout } from "../ui/Callout";

/** 실행 중 그래프 위의 「보고 늦음」 안내. 옅은 점이 있을 때만 노란 구간 설명을 덧붙인다. */
export function LateReportNotice({
  workers,
  hasPartial,
}: {
  workers: WorkerRef[];
  hasPartial: boolean;
}) {
  if (workers.length === 0) return null;
  return (
    <Callout
      variant="warn"
      role="status"
      className="mb-4 [overflow-wrap:anywhere] [word-break:keep-all]"
    >
      <p>
        <span className="font-semibold">{ko.runDetail.lateReportHead(workers.length)}</span>
        {" — "}
        {workerNames(workers)}
      </p>
      {hasPartial && <p className="mt-1">{ko.runDetail.lateReportSub}</p>}
    </Callout>
  );
}
