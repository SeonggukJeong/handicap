// 줄이 많아도 빠르게 고친 찾기들이 앞 구현과 같은 답을 내는가. 앞 구현은 이 파일에만 있다.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RequestMix } from "../../../../api/schemas";
import { addressKey } from "../mixAddress";
import {
  draftFromMix,
  freshKeys,
  initialMixDraft,
  mergeTarget,
  mergeTargets,
  rowLabel,
  rowTexts,
  splitStoredUrl,
  stepUrl,
  type MixRowDraft,
} from "../mixDraft";
import { reopenMix } from "../mixReopen";
import type { MixTable } from "../mixTable";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";

vi.mock("../mixAddress", async (importOriginal) => {
  const real = await importOriginal<typeof import("../mixAddress")>();
  return { ...real, addressKey: vi.fn(real.addressKey) };
});
const asked = vi.mocked(addressKey);
beforeEach(() => {
  asked.mockClear();
});

function random(seed: number) {
  let s = seed;
  return (n: number) => {
    s = (s * 1_103_515_245 + 12_345) % 2_147_483_648;
    return Math.floor((s / 2_147_483_648) * n);
  };
}

function searchedKey(taken: { key: string }[], base: string): string {
  let key = base;
  for (let n = 2; taken.some((t) => t.key === key); n++) key = `${base}#${n}`;
  return key;
}

const oldAddress = (step: { id: string; url: string }, t: MixTable) => {
  const found = t.steps.find((s) => s.id === step.id);
  if (found !== undefined) return addressKey(found.method, found.url);
  const stored = splitStoredUrl(step.url);
  return addressKey(stored.method ?? "", stored.address);
};

function searchedTarget(rows: MixRowDraft[], row: number, t: MixTable): number | null {
  const source = rows[row];
  if (source?.kind !== "steps" || source.steps.length === 0) return null;
  const base = oldAddress(source.steps[0], t).base;
  const at = rows.findIndex(
    (r, k) =>
      k !== row &&
      r.kind === "steps" &&
      r.steps.length > 0 &&
      oldAddress(r.steps[0], t).base === base,
  );
  return at < 0 ? null : at;
}

function searchedTexts(rows: MixRowDraft[], t: MixTable) {
  const labels = rows.map((r) => rowLabel(r, t));
  return rows.map((row, k) => {
    const { name, url } = labels[k];
    const target = searchedTarget(rows, k, t);
    const steps =
      row.kind !== "steps"
        ? [name]
        : row.steps.map((s) => {
            const found = t.steps.find((x) => x.id === s.id);
            return found === undefined ? s.url : `${found.name}\n${stepUrl(found)}`;
          });
    return {
      name,
      url,
      title: steps.join("\n"),
      mergeName: target === null ? null : labels[target].name,
    };
  });
}

describe("줄 찾기", () => {
  it("fresh_keys_are_the_ones_a_search_would_pick", () => {
    const next = random(3);
    const BASES = ["start", "start#2", "start#3", "s:A", "s:A+B", "f:가"];
    let numbered = 0;
    for (let round = 0; round < 300; round++) {
      const taken = Array.from({ length: next(6) }, () => ({ key: BASES[next(6)] }));
      const pick = freshKeys(taken);
      for (let i = 0; i < 12; i++) {
        const base = BASES[next(6)];
        const want = searchedKey(taken, base);
        expect(pick(base)).toBe(want);
        if (want !== base) numbered++;
        taken.push({ key: want });
      }
    }
    expect(numbered).toBeGreaterThan(1_000);
  });

  it("row_texts_are_the_ones_a_search_would_give", () => {
    const next = random(11);
    const ADDRESSES = ["/a", "/a?x=1", "/a?x=2", "/a/", "/b/{{id}}", "/b/{{no}}?q=1", "/c"];
    let merges = 0;
    for (let round = 0; round < 300; round++) {
      const t = tableOf(
        Array.from({ length: 1 + next(8) }, (_, i) =>
          stepInfo(`S${i}`, ADDRESSES[next(7)], [1], `이름 ${i}`, next(4) === 0 ? "POST" : "GET"),
        ),
      );
      const rows = Array.from({ length: 1 + next(9) }, (_, k): MixRowDraft => {
        const kind = next(8);
        if (kind === 0) return { key: `f${k}`, kind: "flow", flow: `흐름 ${k}` };
        if (kind === 1) return { key: `t${k}`, kind: "start" };
        // S8부터는 표에 없는 스텝이다.
        const steps = Array.from({ length: next(4) }, () => ({
          id: `S${next(12)}`,
          url: `${next(3) === 0 ? "" : "GET "}${ADDRESSES[next(7)]}`,
        }));
        return { key: `s${k}`, kind: "steps", steps };
      });
      const want = searchedTexts(rows, t);
      expect(rowTexts(rows, t)).toEqual(want);
      expect(mergeTargets(rows, t)).toEqual(rows.map((_, k) => searchedTarget(rows, k, t)));
      merges += want.filter((x) => x.mergeName !== null).length;
    }
    expect(merges).toBeGreaterThan(300);
  });

  it("each_address_is_worked_out_once_per_row", () => {
    const t = tableOf(Array.from({ length: 150 }, (_, i) => stepInfo(`S${i}`, `/x/${i}`, [1])));
    const d = initialMixDraft(t);
    asked.mockClear();
    rowTexts(d.rows, t);
    expect(asked).toHaveBeenCalledTimes(150);
    asked.mockClear();
    expect(mergeTarget(d, 3, t)).toBeNull();
    expect(asked).toHaveBeenCalledTimes(150);
  });

  it("many_new_steps_are_placed_without_asking_every_row_again", () => {
    const old = Array.from({ length: 50 }, (_, i) => stepInfo(`S${i}`, `/x/${i}`, [1]));
    const added = Array.from({ length: 100 }, (_, i) => stepInfo(`N${i}`, `/x/${i % 75}`, [1]));
    const mix: RequestMix = {
      entry: "rate",
      rows: old.map((s) => ({ steps: [{ id: s.id, url: `GET ${s.url}` }] })),
      points: [{ name: "", at_seconds: 0, values: old.map(() => 1) }],
      repeat: 1,
      length_seconds: 60,
    };
    const d = draftFromMix(mix);
    asked.mockClear();
    const { draft } = reopenMix(d, tableOf([...old, ...added]));
    // 저장된 줄 50개 + 새 주소 25개, 겹친 25개는 새 줄에.
    expect(draft.rows).toHaveLength(75);
    expect(draft.rows.map((r) => (r.kind === "steps" ? r.steps.length : 0))).toEqual([
      ...Array.from({ length: 25 }, () => 3),
      ...Array.from({ length: 25 }, () => 2),
      ...Array.from({ length: 25 }, () => 1),
    ]);
    // 스텝마다 많아야 두 번.
    expect(asked.mock.calls.length).toBeLessThanOrEqual(300);
  });

  it("a_new_step_goes_to_the_first_row_with_its_address", () => {
    const steps = [
      stepInfo("A", "/a", [1, 0], "가"),
      stepInfo("B", "/b", [1, 0], "나"),
      stepInfo("C", "/new", [1, 0], "다"),
      stepInfo("D", "/new", [1, 0], "라"),
      stepInfo("E", "/a", [0, 1], "마"),
    ];
    const d = draftFromMix({
      entry: "rate",
      rows: [
        // C는 주소가 /b에서 /new로 바뀌어 떨어져 나간다.
        {
          steps: [
            { id: "B", url: "GET /b" },
            { id: "C", url: "GET /b" },
          ],
        },
        { steps: [{ id: "A", url: "GET /a" }] },
      ],
      points: [{ name: "", at_seconds: 0, values: [1, 2] }],
      repeat: 1,
      length_seconds: 60,
    });
    const { draft, notices } = reopenMix(d, tableOf(steps, [flowOf("하나"), flowOf("둘")]));
    expect(
      draft.rows.map((r) => (r.kind === "steps" ? r.steps.map((s) => s.id).join("") : r.kind)),
    ).toEqual(["B", "AE", "CD"]);
    expect(notices.filter((n) => n.includes("같은 주소의"))).toEqual([
      "「라」를 같은 주소의 「다」 줄에 넣었습니다.",
      "「마」를 같은 주소의 「가」 줄에 넣었습니다.",
    ]);
  });
});
