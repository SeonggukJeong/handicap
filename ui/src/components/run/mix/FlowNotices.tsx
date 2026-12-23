// 흐름이 둘 이상인 시나리오를 실행할 때의 안내 둘.
import { ko } from "../../../i18n/ko";
import { Button } from "../../Button";
import { Callout } from "../../ui/Callout";

const T = ko.mixRun;
const BOX = "mb-3 px-3 py-2.5 [overflow-wrap:anywhere] [word-break:keep-all]";

/** 「요청별」이 아닌 방식을 고른 동안. */
export function FlowNotice({ flows, onSwitch }: { flows: number; onSwitch: () => void }) {
  return (
    <Callout className={BOX}>
      <p>{T.flowNotice(flows)}</p>
      <p className="mt-1.5">
        {T.flowNoticeAdvice}{" "}
        <button type="button" onClick={onSwitch} className="text-left text-accent-700 underline">
          {T.switchToMix}
        </button>
      </p>
    </Callout>
  );
}

/** 「반복마다 순서대로」 데이터셋이 있는 동안. */
export function SequentialNotice({ onSwitch }: { onSwitch: () => void }) {
  return (
    <Callout variant="warn" className={BOX}>
      {T.sequentialNotice}{" "}
      <Button variant="secondary" size="sm" onClick={onSwitch}>
        {T.switchToRandom}
      </Button>
    </Callout>
  );
}
