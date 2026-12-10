// 조사 고르기. 값 뒤에 붙는 조사를 끝소리로 정한다(화면의 ui/src/i18n/josa.ts를 읽고 따로 쓴 것).
const FORMS = {
  "으로/로": { withFinal: "으로", without: "로", unknown: "(으)로" },
  "이/가": { withFinal: "이", without: "가", unknown: "(이)가" },
  "은/는": { withFinal: "은", without: "는", unknown: "(은)는" },
};

// 영 일 이 삼 사 오 육 칠 팔 구 — 끝소리: 받침 있음 · ㄹ 받침 · 받침 없음
const DIGIT_FINAL = ["other", "rieul", "none", "other", "none", "none", "other", "rieul", "rieul", "none"];

const SKIPPED = new Set([")", "]", "}", "'", '"', "’", "”", "」", "』", " "]);
const HANGUL_FIRST = 0xac00;
const HANGUL_LAST = 0xd7a3;
const RIEUL_FINAL = 8;

/** "none" · "rieul" · "other" · null(모르는 끝소리) */
function finalOf(word) {
  let end = word.length;
  while (end > 0 && SKIPPED.has(word[end - 1])) end -= 1;
  if (end === 0) return null;
  const text = word.slice(0, end);
  if (text.endsWith("ms")) return "none"; // 밀리초
  const ch = text[end - 1];
  if (ch === "%") return "none"; // 퍼센트
  if (ch >= "0" && ch <= "9") return DIGIT_FINAL[Number(ch)];
  const code = ch.charCodeAt(0);
  if (code < HANGUL_FIRST || code > HANGUL_LAST) return null;
  const jong = (code - HANGUL_FIRST) % 28;
  if (jong === 0) return "none";
  return jong === RIEUL_FINAL ? "rieul" : "other";
}

export function josa(word, pair) {
  const f = FORMS[pair];
  const fin = finalOf(word);
  if (fin === null) return f.unknown;
  if (fin === "none") return f.without;
  if (fin === "rieul" && pair === "으로/로") return f.without;
  return f.withFinal;
}
