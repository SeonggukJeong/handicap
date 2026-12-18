import { ko } from "../../i18n/ko";

const BODY_CHECK = /^body check #(\d+): ([\s\S]*)$/;

/**
 * 미리 실행 오류 글. 엔진의 `body check #N: …`는 굵은 「본문 검사 N번째 줄」 머리 + ` — ` + 나머지(엔진 글 그대로)로,
 * 그 밖의 글은 그대로 보인다.
 */
export function TraceErrorText({ text }: { text: string }) {
  const m = BODY_CHECK.exec(text);
  if (!m) return <>{text}</>;
  return (
    <>
      <span className="font-semibold">{ko.common.bodyCheckHead(Number(m[1]))}</span>
      {` — ${m[2]}`}
    </>
  );
}
