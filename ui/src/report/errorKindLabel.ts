import { ko } from "../i18n/ko";

const OTHER_OS = /^other_os_([1-9][0-9]{0,4})$/;

/** 전송 실패 종류(와이어 글자)의 화면 라벨. 모르는 종류는 글자 그대로. */
export function errorKindLabel(kind: string): string {
  const { labels, otherOs } = ko.report.errorKinds;
  if (Object.hasOwn(labels, kind)) return labels[kind];
  const m = OTHER_OS.exec(kind);
  return m ? otherOs(m[1]) : kind;
}
