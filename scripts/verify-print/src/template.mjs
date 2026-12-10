// 낱말 함수에서 정규식·고정 글자 조각을 만든다. 표 묶음과 문장 묶음이 함께 쓴다.
// 낱말 함수는 단계 이름·머리글 같은 대상의 글자를 품을 수 있다. 칸 자리 표시는 그 글에 없는 글자로 골라,
// 대상의 글자가 칸이나 자르는 자리가 되지 않게 한다.

const NEVER = /(?!)/u;
const escRe = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** 칸을 빈 글자로 채운 글에 없는 사용 영역(U+E000–U+F8FF) 글자. 모두 들어 있으면 null. */
function markFor(fn, n) {
  const plain = fn(...Array.from({ length: n }, () => ""));
  for (let c = 0xe000; c <= 0xf8ff; c += 1) {
    const ch = String.fromCodePoint(c);
    if (!plain.includes(ch)) return ch;
  }
  return null;
}

/** 템플릿 함수에서 정규식을 만든다. 칸마다 patterns의 한 조각이 글에 나온 차례대로 캡처 그룹이 된다.
 *  칸이 저마다 한 번씩 나오지 않으면 어떤 글에도 맞지 않는 정규식(그 문장은 알 수 없는 문장 쪽으로 간다). */
export function tpl(fn, patterns) {
  const mark = markFor(fn, patterns.length);
  if (mark === null) return NEVER;
  const pieces = fn(...patterns.map((_, i) => `${mark}${i}${mark}`)).split(mark);
  if (pieces.length !== 2 * patterns.length + 1) return NEVER;
  const used = new Set();
  let src = "";
  for (let k = 0; k < pieces.length; k += 1) {
    if (k % 2 === 0) {
      src += escRe(pieces[k]);
      continue;
    }
    const i = /^\d+$/.test(pieces[k]) ? Number(pieces[k]) : -1;
    if (i < 0 || i >= patterns.length || used.has(i)) return NEVER;
    used.add(i);
    src += `(${patterns[i]})`;
  }
  return new RegExp(`^${src}$`, "u");
}

/** 템플릿 함수의 칸 앞·뒤 고정 글자(칸 하나짜리 함수만). */
export function splitTpl(fn) {
  const mark = markFor(fn, 1);
  const pieces = mark === null ? [] : fn(mark).split(mark);
  if (pieces.length !== 2) throw new Error("칸이 하나인 낱말 함수가 아님");
  const [head, tail] = pieces;
  return { head, tail };
}
