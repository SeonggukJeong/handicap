// 낱말 함수에서 정규식·고정 글자 조각을 만든다. 표 묶음과 문장 묶음이 함께 쓴다.
/** 템플릿 함수에서 정규식을 만든다. 칸마다 patterns의 한 조각이 들어간다. */
export function tpl(fn, patterns) {
  const text = fn(...patterns.map((_, i) => `\u0001${i}\u0001`));
  const esc = text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(`^${esc.replace(/\u0001(\d)\u0001/g, (_, i) => `(${patterns[Number(i)]})`)}$`, "u");
}

/** 템플릿 함수의 칸 앞·뒤 고정 글자(칸 하나짜리 함수만). */
export function splitTpl(fn) {
  const [head, tail] = fn("\u0001").split("\u0001");
  return { head, tail };
}
