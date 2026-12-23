import {
  parseDocument,
  Document,
  isAlias,
  isMap,
  isNode,
  isSeq,
  isScalar,
  visit,
  Scalar,
  YAMLMap,
  YAMLSeq,
  type Node,
} from "yaml";
import { z } from "zod";
import {
  ScenarioModel,
  StepModel,
  type Scenario,
  type Step,
  type Condition,
  type Extract,
  type BodyLine,
  type FailureFields,
  type StatusLine,
  type ThinkTime,
} from "./model";
import { CAST_KEYWORDS } from "./cast";
import type { GenSpec } from "./genVars";

export type BranchSel = { kind: "then" } | { kind: "else" } | { kind: "elif"; index: number };

export type ParseOk = { doc: Document.Parsed; model: Scenario };
export type ParseErr = { error: string };
export type ParseResult = ParseOk | ParseErr;

export type Edit =
  | { type: "setName"; value: string }
  | { type: "setCookieJar"; value: "auto" | "off" }
  | { type: "setDefaultThinkTime"; value: ThinkTime | undefined }
  | { type: "setNotes"; value: string | undefined }
  | {
      type: "setStepsThinkTime";
      stepIds: ReadonlyArray<string>;
      value: ThinkTime | undefined;
    }
  | { type: "setVariable"; key: string; value: string }
  | { type: "setVariableGen"; key: string; spec: GenSpec }
  | { type: "removeVariable"; key: string }
  | { type: "addStep"; id: string; name: string }
  | { type: "addSetupStep"; id: string; name: string }
  | { type: "addLoopStep"; id: string; name: string; childId: string }
  | { type: "addStepInLoop"; loopId: string; id: string; name: string }
  | { type: "setLoopRepeat"; loopId: string; repeat: number | undefined }
  | { type: "setLoopWhile"; loopId: string; cond: Condition | undefined }
  | { type: "setLoopKeepThink"; loopId: string; keep: boolean }
  | { type: "addIfStep"; id: string; name: string; childId: string }
  | { type: "setIfCond"; ifId: string; cond: Condition }
  | { type: "setElifCond"; ifId: string; index: number; cond: Condition }
  | { type: "addStepInBranch"; ifId: string; branch: BranchSel; id: string; name: string }
  | {
      type: "addLoopInBranch";
      ifId: string;
      branch: BranchSel;
      id: string;
      name: string;
      childId: string;
    }
  | { type: "addIfInLoop"; loopId: string; id: string; name: string; childId: string }
  | { type: "addElif"; ifId: string; childId: string }
  | { type: "removeElif"; ifId: string; index: number }
  | { type: "addParallelStep"; id: string; name: string; branch1Id: string; branch2Id: string }
  | { type: "addBranch"; parallelId: string; name: string; childId: string }
  | { type: "removeBranch"; parallelId: string; index: number }
  | {
      type: "addStepInParallelBranch";
      parallelId: string;
      branchIndex: number;
      id: string;
      name: string;
    }
  | { type: "setBranchName"; parallelId: string; branchIndex: number; name: string }
  | { type: "removeStep"; stepId: string }
  | { type: "moveStepSection"; stepId: string; to: "setup" | "steps" }
  | { type: "moveStep"; stepId: string; toIndex: number }
  | { type: "reparentStep"; stepId: string; parentId: string | null; band: string; index: number }
  | {
      type: "setStepField";
      stepId: string;
      path: ReadonlyArray<string>;
      value: unknown;
    }
  | {
      /** 상태 코드 줄 노드만 지우고 새 상태 줄을 맨 앞에 넣는다. 본문 줄 노드(주석 포함)는 그대로. */
      type: "setStepStatusLines";
      stepId: string;
      lines: ReadonlyArray<StatusLine>;
    }
  | {
      /** `failure_fields` 칸 쓰기(`null`이면 키 삭제). 기존 맵은 노드를 살려 주석을 보존한다. */
      type: "setStepFailureFields";
      stepId: string;
      fields: FailureFields | null;
    }
  | {
      /** 본문 줄 중 `index`(0부터)번째 노드만 새 노드로(`null`이면 삭제, `index === 개수`면 맨 뒤에 붙임). */
      type: "setStepBodyCheck";
      stepId: string;
      index: number;
      line: BodyLine | null;
    }
  | {
      type: "setStepExtract";
      stepId: string;
      extract: ReadonlyArray<Extract>;
    }
  | { type: "renameVariable"; oldName: string; newName: string }
  | { type: "renameParallelVar"; branchName: string; oldName: string; newName: string }
  | { type: "insertSteps"; afterTopIndex: number | null; stepsYaml: string }
  // ── 흐름 나누기 ── `index`·`flowIndex`는 0부터. `step`은 YAML에 쓰는 모양의 새 스텝.
  | {
      type: "addMix";
      id: string;
      name: string;
      flows: ReadonlyArray<{ name: string; steps: ReadonlyArray<object> }>;
    }
  | { type: "addFlow"; name: string; step: object }
  | { type: "addStepInFlow"; flowIndex: number; step: object }
  | { type: "copyStepToNewFlow"; stepId: string; newId: string; name: string }
  | { type: "renameFlow"; index: number; name: string }
  | { type: "moveFlow"; index: number; toIndex: number }
  | { type: "removeFlow"; index: number }
  /** 흐름의 스텝을 흐름 나누기 자리에 차례로 놓는다. `skipIds`는 버린다. */
  | { type: "dissolveMix"; skipIds: ReadonlyArray<string> }
  /** 스텝이 없는 흐름을 지운다. 흐름이 하나도 남지 않으면 흐름 나누기까지. */
  | { type: "pruneEmptyFlows" };

export function parseScenarioDoc(yamlText: string): ParseResult {
  let doc: Document.Parsed;
  try {
    doc = parseDocument(yamlText, { prettyErrors: true });
  } catch (e) {
    return { error: (e as Error).message };
  }
  if (doc.errors.length > 0) {
    return { error: doc.errors.map((e) => e.message).join("; ") };
  }
  const js = doc.toJS({ maxAliasCount: 100 });
  const normalized = normalizeForModel(js);
  const parsed = ScenarioModel.safeParse(normalized);
  if (!parsed.success) {
    return {
      error: parsed.error.issues.map((i) => `${i.path.join(".")}: ${i.message}`).join("; "),
    };
  }
  return { doc, model: parsed.data };
}

export function serializeDoc(doc: Document): string {
  quoteServerDivergentScalars(doc);
  return String(doc);
}

// `yaml`(1.2 core)은 문자열로 읽어 평문으로 쓰지만 서버 serde_yaml 0.9는 정수로 읽는 글자.
// serde_yaml로 대조해 확정한 집합이다(0x·0o는 부호가 붙을 때만 갈린다 — 부호 없는 것은 `yaml`도 정수).
const SERDE_ONLY_INT = /^(?:[+-]?0b[01]+|[+-]0o[0-7]+|[+-]0x[0-9a-fA-F]+)$/;

/**
 * 문자열인 평문 글자(키·값) 가운데 서버(serde_yaml = libyaml)가 다르게 읽는 것을 큰따옴표로 감싼다.
 * ① flow 표기(`{ }`·`[ ]`) 안에서 `?`·`:`로 시작 — `yaml`은 `{ sec-ch-ua-mobile: ?0 }`를 평문으로 쓰지만
 *    libyaml은 flow 안의 `?`·`:`를 키/값 표시로 읽어 파싱 오류를 내거나(`?0`·`:v`) 키를 조용히 바꾼다
 *    (`{ ?c: 1 }` → `c`). block 표기는 양쪽이 같게 읽으므로 건드리지 않는다.
 * ② 어디서든 `0b101`·`+0x1F`·`-0o17` 꼴 — serde_yaml이 정수로 읽어 문자열 칸(헤더 값 등)이 타입 오류.
 */
function quoteServerDivergentScalars(doc: Document): void {
  const isFlow = (n: unknown): boolean => (isMap(n) || isSeq(n)) && n.flow === true;
  // `setIn`·`set`으로 넣은 키·값은 노드가 아니라 날 문자열일 수 있다 — 그때는 노드로 바꿔 돌려준다.
  const quoted = (v: unknown, inFlow: boolean): unknown => {
    const text = isScalar(v) ? v.value : v;
    if (typeof text !== "string") return v;
    const flowIndicator = inFlow && (text[0] === "?" || text[0] === ":");
    if (!flowIndicator && !SERDE_ONLY_INT.test(text)) return v;
    if (isScalar(v)) {
      if (v.type === undefined || v.type === Scalar.PLAIN) v.type = Scalar.QUOTE_DOUBLE;
      return v;
    }
    const node = new Scalar(text);
    node.type = Scalar.QUOTE_DOUBLE;
    return node;
  };
  visit(doc, {
    Pair(_key, pair, path) {
      const inFlow = path.some(isFlow);
      pair.key = quoted(pair.key, inFlow);
      pair.value = quoted(pair.value, inFlow);
    },
    Seq(_key, seq, path) {
      const inFlow = isFlow(seq) || path.some(isFlow);
      seq.items = seq.items.map((item) => quoted(item, inFlow));
    },
  });
}

/**
 * 시나리오 YAML의 `name:`만 바꾼 새 YAML 문자열을 반환(주석·다른 키 보존,
 * `setName` Edit과 동일한 Document API targeted edit). 복제(clone)용 단일 진입 헬퍼.
 * PLAIN scalar로 set해 원본의 인용 스타일 상속을 피한다.
 */
export function renameScenarioYaml(yamlText: string, newName: string): string {
  const doc = parseDocument(yamlText);
  if (doc.errors.length > 0) {
    throw new Error(doc.errors.map((e) => e.message).join("; "));
  }
  doc.setIn(["name"], plainScalar(newName));
  return serializeDoc(doc);
}

export function applyEdit(doc: Document, edit: Edit): void {
  switch (edit.type) {
    case "setName":
      doc.setIn(["name"], plainScalar(edit.value));
      return;
    case "setCookieJar":
      doc.setIn(["cookie_jar"], plainScalar(edit.value));
      return;
    case "setDefaultThinkTime":
      if (edit.value === undefined) {
        doc.deleteIn(["default_think_time"]); // removeVariable arm과 같은 삭제 API
      } else {
        doc.setIn(["default_think_time"], {
          min_ms: edit.value.min_ms,
          max_ms: edit.value.max_ms,
        });
      }
      return;
    case "setNotes":
      if (edit.value === undefined) {
        doc.deleteIn(["notes"]);
      } else {
        // plainScalar 금지 — PLAIN 강제는 멀티라인을 못 담는다. raw setIn이 setVariable
        // 이디엄이고, 멀티라인은 yaml 라이브러리가 block scalar로 직렬화한다.
        doc.setIn(["notes"], edit.value);
      }
      return;
    case "setVariable":
      ensureMap(doc, ["variables"]);
      doc.setIn(["variables", edit.key], edit.value);
      return;
    case "setVariableGen": {
      ensureMap(doc, ["variables"]);
      // spec은 GenSpecModel 통과형 — undefined 필드 제거(clean) 후 createNode. 앵커/별칭이
      // 안 생기는 실제 이유는 clean이 매 호출 새 객체라서가 아니라, yaml의
      // Document.createNode()가 호출마다 anchors.createNodeAnchors()로 sourceObjects
      // map을 새로 만들기 때문이다 — 별칭 감지는 *단일* createNode 호출의 순회 안에서
      // 동일 참조가 반복될 때만 발동하고, applyEdit은 디스패치당 createNode를 1회만
      // 부르는 이 API 패턴이라 spec 객체를 재사용해도 구조적으로 앵커가 생길 수 없다.
      // clean은 별개 목적 — yaml 라이브러리의 기본 `keepUndefined: false`가 undefined 필드를
      // 이미 걸러내므로 엄밀히는 불필요하지만, 그 기본값에 암묵 의존하지 않고 명시적으로
      // 방어하기 위함이다(dynamic-vars final review, tighten-optional).
      // refresh는 항상 맨 끝 키(엔진 방출 순서와 일치, spec 2026-10-17-genvar-per-request §5) —
      // `{...spec, offset}`처럼 spec에 없던 키를 더하는 편집은 그 키를 refresh 뒤에 붙인다.
      const { refresh, ...rest } = edit.spec;
      const ordered = refresh === undefined ? rest : { ...rest, refresh };
      const clean = Object.fromEntries(Object.entries(ordered).filter(([, v]) => v !== undefined));
      const node = doc.createNode(clean);
      // pick/rest 문자열은 항상 큰따옴표 — yaml(1.2 core)은 `0b101`·`+0x1F`·`-0o7`을 평문으로 두지만
      // serde_yaml은 그걸 정수로 읽어 미리보기(문자열)와 와이어(숫자)가 갈린다(엔진 무변경으로 해소).
      if (edit.spec.gen === "pick_array" && isMap(node)) {
        for (const key of ["pick", "rest"]) {
          const n = node.get(key, true);
          if (isScalar(n) && typeof n.value === "string") n.type = Scalar.QUOTE_DOUBLE;
        }
      }
      doc.setIn(["variables", edit.key], node);
      return;
    }
    case "removeVariable":
      doc.deleteIn(["variables", edit.key]);
      return;
    case "addStep": {
      ensureSeq(doc, ["steps"]);
      const steps = doc.getIn(["steps"]) as YAMLSeq;
      steps.add(defaultHttpStepNode(doc, edit.id, edit.name));
      return;
    }
    case "addSetupStep": {
      ensureSetupSeq(doc).add(defaultHttpStepNode(doc, edit.id, edit.name));
      return;
    }
    case "addLoopStep": {
      ensureSeq(doc, ["steps"]);
      const steps = doc.getIn(["steps"]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "loop",
        repeat: 1,
        do: [
          {
            id: edit.childId,
            name: "Step 1",
            type: "http",
            request: { method: "GET", url: "/" },
          },
        ],
      });
      steps.add(node);
      return;
    }
    case "addStepInLoop": {
      const loopPath = findStepPath(doc, edit.loopId);
      if (loopPath === null) return;
      ensureSeq(doc, [...loopPath, "do"]);
      const body = doc.getIn([...loopPath, "do"]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "http",
        request: { method: "GET", url: "/" },
      });
      body.add(node);
      return;
    }
    case "setLoopRepeat": {
      const loopPath = findStepPath(doc, edit.loopId);
      if (loopPath === null) return;
      if (edit.repeat === undefined) doc.deleteIn([...loopPath, "repeat"]);
      else doc.setIn([...loopPath, "repeat"], edit.repeat);
      return;
    }
    case "setLoopWhile": {
      const loopPath = findStepPath(doc, edit.loopId);
      if (loopPath === null) return;
      if (edit.cond === undefined) {
        doc.deleteIn([...loopPath, "while"]);
        doc.deleteIn([...loopPath, "keep_think"]);
        // repeat 없는 무조건 loop은 엔진이 한 번만 돌리지만(관대) UI가 작성 게이트라 만들지 않는다 —
        // 조건을 지우면 repeat: 1인 loop으로 남긴다.
        if (!doc.hasIn([...loopPath, "repeat"])) doc.setIn([...loopPath, "repeat"], 1);
      } else {
        doc.setIn([...loopPath, "while"], doc.createNode(edit.cond));
      }
      return;
    }
    case "setLoopKeepThink": {
      const loopPath = findStepPath(doc, edit.loopId);
      if (loopPath === null) return;
      if (edit.keep) doc.deleteIn([...loopPath, "keep_think"]);
      else doc.setIn([...loopPath, "keep_think"], false);
      return;
    }
    case "addIfStep": {
      ensureSeq(doc, ["steps"]);
      const steps = doc.getIn(["steps"]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "if",
        cond: { left: "", op: "eq", right: "" },
        then: [
          {
            id: edit.childId,
            name: "Step 1",
            type: "http",
            request: { method: "GET", url: "/" },
          },
        ],
      });
      steps.add(node);
      return;
    }
    case "setIfCond": {
      const ifPath = findStepPath(doc, edit.ifId);
      if (ifPath === null) return;
      doc.setIn([...ifPath, "cond"], doc.createNode(cleanCond(edit.cond)));
      return;
    }
    case "setElifCond": {
      const ifPath = findStepPath(doc, edit.ifId);
      if (ifPath === null) return;
      doc.setIn([...ifPath, "elif", edit.index, "cond"], doc.createNode(cleanCond(edit.cond)));
      return;
    }
    case "addStepInBranch": {
      const ifPath = findStepPath(doc, edit.ifId);
      if (ifPath === null) return;
      const bp = branchPath(edit.branch);
      ensureSeq(doc, [...ifPath, ...bp]);
      const body = doc.getIn([...ifPath, ...bp]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "http",
        request: { method: "GET", url: "/" },
      });
      body.add(node);
      return;
    }
    case "addLoopInBranch": {
      const ifPath = findStepPath(doc, edit.ifId);
      if (ifPath === null) return;
      const bp = branchPath(edit.branch);
      ensureSeq(doc, [...ifPath, ...bp]);
      const body = doc.getIn([...ifPath, ...bp]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "loop",
        repeat: 1,
        do: [
          {
            id: edit.childId,
            name: "Step 1",
            type: "http",
            request: { method: "GET", url: "/" },
          },
        ],
      });
      body.add(node);
      return;
    }
    case "addIfInLoop": {
      const loopPath = findStepPath(doc, edit.loopId);
      if (loopPath === null) return;
      ensureSeq(doc, [...loopPath, "do"]);
      const body = doc.getIn([...loopPath, "do"]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "if",
        cond: { left: "", op: "eq", right: "" },
        then: [
          {
            id: edit.childId,
            name: "Step 1",
            type: "http",
            request: { method: "GET", url: "/" },
          },
        ],
      });
      body.add(node);
      return;
    }
    case "addElif": {
      const ifPath = findStepPath(doc, edit.ifId);
      if (ifPath === null) return;
      ensureSeq(doc, [...ifPath, "elif"]);
      const elif = doc.getIn([...ifPath, "elif"]) as YAMLSeq;
      const node = doc.createNode({
        cond: { left: "", op: "eq", right: "" },
        then: [
          {
            id: edit.childId,
            name: "Step 1",
            type: "http",
            request: { method: "GET", url: "/" },
          },
        ],
      });
      elif.add(node);
      return;
    }
    case "removeElif": {
      const ifPath = findStepPath(doc, edit.ifId);
      if (ifPath === null) return;
      doc.deleteIn([...ifPath, "elif", edit.index]);
      return;
    }
    case "addParallelStep": {
      ensureSeq(doc, ["steps"]);
      const steps = doc.getIn(["steps"]) as YAMLSeq;
      const seed = (id: string) => ({
        id,
        name: "Step 1",
        type: "http",
        request: { method: "GET", url: "/" },
      });
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "parallel",
        branches: [
          { name: "branch1", steps: [seed(edit.branch1Id)] },
          { name: "branch2", steps: [seed(edit.branch2Id)] },
        ],
      });
      steps.add(node);
      return;
    }
    case "addBranch": {
      const path = findStepPath(doc, edit.parallelId);
      if (path === null) return;
      ensureSeq(doc, [...path, "branches"]);
      const branches = doc.getIn([...path, "branches"]) as YAMLSeq;
      const node = doc.createNode({
        name: edit.name,
        steps: [
          {
            id: edit.childId,
            name: "Step 1",
            type: "http",
            request: { method: "GET", url: "/" },
          },
        ],
      });
      branches.add(node);
      return;
    }
    case "removeBranch": {
      const path = findStepPath(doc, edit.parallelId);
      if (path === null) return;
      doc.deleteIn([...path, "branches", edit.index]);
      return;
    }
    case "addStepInParallelBranch": {
      const path = findStepPath(doc, edit.parallelId);
      if (path === null) return;
      ensureSeq(doc, [...path, "branches", edit.branchIndex, "steps"]);
      const body = doc.getIn([...path, "branches", edit.branchIndex, "steps"]) as YAMLSeq;
      const node = doc.createNode({
        id: edit.id,
        name: edit.name,
        type: "http",
        request: { method: "GET", url: "/" },
      });
      body.add(node);
      return;
    }
    case "setBranchName": {
      const path = findStepPath(doc, edit.parallelId);
      if (path === null) return;
      doc.setIn([...path, "branches", edit.branchIndex, "name"], plainScalar(edit.name));
      return;
    }
    case "removeStep": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      const mix = findMixFlows(doc);
      const removesMix = mix !== null && path.length === 2 && path[1] === mix.index;
      pinFlowComment(doc, path.slice(0, -1));
      doc.deleteIn(path);
      if (removesMix) {
        const { top, index, flows } = mix;
        const last = flowSteps(flows.items[flows.items.length - 1]);
        moveTailComment(top, index, joinComments(last?.comment, flows.comment));
      }
      if (path[0] === "setup") dropEmptySetup(doc);
      return;
    }
    case "moveStepSection": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      const parentPath = path.slice(0, -1);
      const movable =
        edit.to === "setup"
          ? path[0] === "steps" && (path.length === 2 || isFlowStepsPath(parentPath))
          : path[0] === "setup" && path.length === 3;
      if (!movable) return;
      pinFlowComment(doc, parentPath);
      const fromSeq = doc.getIn(parentPath) as YAMLSeq;
      const [node] = fromSeq.items.splice(path[path.length - 1] as number, 1);
      if (edit.to === "setup") {
        const target = ensureSetupSeq(doc);
        target.items.push(node);
      } else {
        ensureSeq(doc, ["steps"]);
        (doc.getIn(["steps"]) as YAMLSeq).items.push(node);
        dropEmptySetup(doc);
      }
      return;
    }
    case "moveStep": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      // Reorder within the step's own parent sequence (top-level or a loop body).
      const parentPath = path.slice(0, -1);
      pinFlowComment(doc, parentPath);
      const fromIdx = path[path.length - 1] as number;
      const parent = doc.getIn(parentPath) as YAMLSeq;
      const node = parent.items[fromIdx];
      parent.items.splice(fromIdx, 1);
      parent.items.splice(edit.toIndex, 0, node);
      return;
    }
    case "reparentStep": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      const targetSeqPath = bandSeqPath(doc, edit.parentId, edit.band);
      if (targetSeqPath === null) return;
      const parentPath = path.slice(0, -1);
      pinFlowComment(doc, parentPath);
      pinFlowComment(doc, targetSeqPath);
      const fromIdx = path[path.length - 1] as number;
      const parent = doc.getIn(parentPath) as YAMLSeq;
      // 타깃 seq *노드*를 splice-out 전에 잡는다 — splice-out이 형제 인덱스를
      // 밀면 경로 기반 재해석이 어긋나지만 노드 참조는 불변(리뷰 r1 FR류 방어).
      let target: unknown =
        targetSeqPath[0] === "setup" ? ensureSetupSeq(doc) : doc.getIn(targetSeqPath);
      if (!isSeq(target)) {
        // 빈(부재) else 밴드 — block seq로 생성(빈 flow seq splice = 한 줄 flow 직렬화 함정)
        doc.setIn(targetSeqPath, doc.createNode([]));
        target = doc.getIn(targetSeqPath);
      }
      const targetSeq = target as YAMLSeq;
      targetSeq.flow = false;
      const node = parent.items[fromIdx];
      parent.items.splice(fromIdx, 1);
      // 방어: 같은 seq로의 강하 케이스(리졸버는 same-band를 moveStep으로 위임하지만
      // variant 자체는 total하게) — splice-out으로 밀린 인덱스 보정.
      const idx = targetSeq === parent && edit.index > fromIdx ? edit.index - 1 : edit.index;
      targetSeq.items.splice(Math.min(idx, targetSeq.items.length), 0, node);
      if (path[0] === "setup") dropEmptySetup(doc);
      return;
    }
    case "setStepField": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      const fullPath: Array<string | number> = [...path, ...edit.path];
      if (edit.value === undefined) {
        doc.deleteIn(fullPath);
        return;
      }
      // Objects/arrays must be wrapped in a Node so the AST stays well-formed.
      // Primitives fall through and yaml's setIn handles them natively.
      const node =
        typeof edit.value === "object" && edit.value !== null
          ? doc.createNode(edit.value)
          : edit.value;
      doc.setIn(fullPath, node);
      return;
    }
    case "setStepsThinkTime": {
      // setStepField와 같은 경로 로직을 id마다 반복한다. 모든 mutation이 이 함수 안에서
      // 끝난 뒤 dispatch가 한 번만 재파싱·커밋하므로 관측 가능한 부분 적용 상태가 없다.
      for (const stepId of edit.stepIds) {
        const path = findStepPath(doc, stepId);
        if (path === null) continue; // 못 찾은 id는 조용히 건너뛴다
        const full: Array<string | number> = [...path, "think_time"];
        if (edit.value === undefined) {
          doc.deleteIn(full);
        } else {
          doc.setIn(full, doc.createNode(edit.value));
        }
      }
      return;
    }
    case "setStepStatusLines": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      const cur = doc.getIn([...path, "assert"], true);
      // 본문 줄이 없으면 assert 노드를 통째로 쓴다(지운 옛 setStepAssert와 바이트 같다 — R1).
      if (!isSeq(cur) || !cur.items.some(isBodyNode)) {
        doc.setIn([...path, "assert"], statusSeqNode(doc, edit.lines));
        return;
      }
      cur.items = [
        ...edit.lines.map((l) => statusItemNode(doc, l)),
        ...cur.items.filter((it) => !isStatusNode(it)),
      ];
      return;
    }
    case "setStepFailureFields": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      const full: Array<string | number> = [...path, "failure_fields"];
      if (edit.fields === null) {
        doc.deleteIn(full);
        return;
      }
      const cur = doc.getIn(full, true);
      if (!isMap(cur)) {
        doc.setIn(full, doc.createNode(edit.fields));
        return;
      }
      doc.setIn([...full, "code"], edit.fields.code);
      if (edit.fields.message === undefined) {
        // `message: null`·`message:` 줄까지 맵에서 지운다(setIn(undefined)은 줄을 남긴다).
        cur.delete("message");
      } else {
        doc.setIn([...full, "message"], edit.fields.message);
      }
      return;
    }
    case "setStepBodyCheck": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      let seq = doc.getIn([...path, "assert"], true);
      if (!isSeq(seq)) {
        if (edit.line === null) return;
        doc.setIn([...path, "assert"], new YAMLSeq());
        seq = doc.getIn([...path, "assert"], true);
        if (!isSeq(seq)) return;
      }
      const at: number[] = [];
      seq.items.forEach((it, i) => {
        if (isBodyNode(it)) at.push(i);
      });
      if (edit.index < 0 || edit.index > at.length) return;
      if (edit.line === null) {
        if (edit.index < at.length) seq.items.splice(at[edit.index], 1);
        return;
      }
      const node = bodyCheckNode(edit.line);
      if (edit.index < at.length) {
        seq.items[at[edit.index]] = node;
      } else {
        // flow 꼴(`assert: []`·`assert: [ { status: 200 } ]`)에 줄을 더하면 블록 꼴로.
        seq.flow = false;
        seq.items.push(node);
      }
      return;
    }
    case "setStepExtract": {
      const path = findStepPath(doc, edit.stepId);
      if (path === null) return;
      if (edit.extract.length === 0) {
        doc.deleteIn([...path, "extract"]);
        return;
      }
      const node = doc.createNode(edit.extract);
      // default는 항상 큰따옴표 — yaml(1.2 core)은 `0b101`을 평문으로 두지만 serde_yaml은 정수로
      // 읽어 엔진이 타입 에러를 낸다(scenario/CLAUDE.md pick-array 줄). 기본값 없는 항목은 무변경.
      if (isSeq(node)) {
        for (const item of node.items) {
          if (!isMap(item)) continue;
          const d = item.get("default", true);
          if (isScalar(d) && typeof d.value === "string") d.type = Scalar.QUOTE_DOUBLE;
        }
      }
      doc.setIn([...path, "extract"], node);
      return;
    }
    case "renameVariable": {
      const { oldName, newName } = edit;
      // (a) variables 맵 키를 in-place rename — 값 노드·주석·위치 보존(deleteIn+setIn 금지).
      const vars = doc.getIn(["variables"]);
      if (isMap(vars)) {
        for (const pair of vars.items) {
          const k = pair.key;
          const kv = isScalar(k) ? k.value : k;
          if (kv === oldName) {
            if (isScalar(k)) k.value = newName;
            else pair.key = plainScalar(newName);
            break;
          }
        }
      }
      // (b) 구조적: 준비 스텝 + 전 스텝 트리의 extract[].var === oldName → newName (bare-scalar-any-match 금지).
      renameExtractVars(doc.getIn(["setup", "steps"]), oldName, newName);
      renameExtractVars(doc.getIn(["steps"]), oldName, newName);
      // (c)+(d) 텍스트: 모든 스칼라 VALUE의 {{old}}/{{old:cast}} base만 재작성(cast·공백·나머지 byte 보존).
      // lookahead는 splitFlowToken(flowToken.ts)의 base 판정과 대칭이어야 한다 — 콜론/공백
      // 뒤가 CAST_KEYWORDS일 때만 base가 잘린다. 그 외(non-keyword suffix)는 base가 전체
      // 토큰(`old:foo`/`old bar`)이라 oldName과 다르므로 rename 대상이 아니다.
      const castAlt = CAST_KEYWORDS.join("|");
      const re = new RegExp(
        `\\{\\{(\\s*)${escapeRegExp(oldName)}(?=\\s*\\}\\}|\\s*:\\s*(?:${castAlt})\\s*\\}\\})`,
        "g",
      );
      visit(doc, {
        Scalar(key, node) {
          if (key === "key") return; // 맵 키는 verbatim (헤더/JSON 키; variables 키는 (a) 소유)
          if (typeof node.value !== "string") return;
          const next = node.value.replace(re, (_m, ws: string) => `{{${ws}${newName}`);
          if (next !== node.value) node.value = next;
        },
      });
      return;
    }
    case "renameParallelVar": {
      const { branchName, oldName, newName } = edit;
      const castAlt = CAST_KEYWORDS.join("|");
      // (b) 분기 내부 bare — 슬라이스 A와 대칭 lookahead(splitFlowToken base 정확일치).
      const bareRe = new RegExp(
        `\\{\\{(\\s*)${escapeRegExp(oldName)}(?=\\s*\\}\\}|\\s*:\\s*(?:${castAlt})\\s*\\}\\})`,
        "g",
      );
      // (a)+(b): 이름이 branchName인 모든 parallel branch(맨 위·흐름 안, 여러 노드 포함).
      for (const node of parallelNodeCandidates(doc.getIn(["steps"]))) {
        const branches = node.get("branches");
        if (!isSeq(branches)) continue;
        for (const br of branches.items) {
          if (!isMap(br)) continue;
          if (br.get("name") !== branchName) continue;
          const brSteps = br.get("steps");
          if (!isSeq(brSteps)) continue;
          // (a) 구조적 extract var — branch-스코프.
          renameExtractVars(brSteps, oldName, newName);
          // (b) 분기 내부 bare {{oldName}} base만 재작성(map 키 미오염).
          visit(brSteps, {
            Scalar(key, n) {
              if (key === "key") return;
              if (typeof n.value !== "string") return;
              const next = n.value.replace(bareRe, (_m, ws: string) => `{{${ws}${newName}`);
              if (next !== n.value) n.value = next;
            },
          });
        }
      }
      // (c) 다운스트림 {{branchName.oldName}} → {{branchName.newName}}, 전-doc, base 정확일치.
      const nsRe = new RegExp(
        `\\{\\{(\\s*)${escapeRegExp(branchName)}\\.${escapeRegExp(oldName)}(?=\\s*\\}\\}|\\s*:\\s*(?:${castAlt})\\s*\\}\\})`,
        "g",
      );
      visit(doc, {
        Scalar(key, n) {
          if (key === "key") return;
          if (typeof n.value !== "string") return;
          const next = n.value.replace(nsRe, (_m, ws: string) => `{{${ws}${branchName}.${newName}`);
          if (next !== n.value) n.value = next;
        },
      });
      return;
    }
    case "insertSteps": {
      ensureSeq(doc, ["steps"]);
      const steps = doc.getIn(["steps"]) as YAMLSeq;
      const frag = parseDocument(edit.stepsYaml);
      if (!isSeq(frag.contents)) return;
      // 빈 시나리오의 `steps: []`는 flow seq — 그대로 splice하면 전체가 한 줄
      // flow 스타일(`steps: [{...}]`)로 직렬화돼 YAML 탭이 흉해진다. block으로 전환.
      if (steps.items.length === 0) steps.flow = false;
      const at = edit.afterTopIndex === null ? steps.items.length : edit.afterTopIndex + 1;
      steps.items.splice(at, 0, ...frag.contents.items);
      return;
    }
    case "addMix": {
      ensureSeq(doc, ["steps"]);
      const steps = doc.getIn(["steps"]) as YAMLSeq;
      steps.add(
        doc.createNode({ id: edit.id, name: edit.name, type: "mix", flows: [...edit.flows] }),
      );
      return;
    }
    case "addFlow": {
      const at = findMixFlows(doc);
      if (at === null) return;
      at.flows.add(doc.createNode({ name: edit.name, steps: [edit.step] }));
      return;
    }
    case "addStepInFlow": {
      const steps = flowSteps(findMixFlows(doc)?.flows.items[edit.flowIndex]);
      if (steps === null) return;
      steps.add(doc.createNode(edit.step));
      return;
    }
    case "copyStepToNewFlow": {
      const at = findMixFlows(doc);
      const path = findStepPath(doc, edit.stepId);
      if (at === null || path === null) return;
      const parent = doc.getIn(path.slice(0, -1)) as YAMLSeq;
      const index = path[path.length - 1] as number;
      const copy = cloneWithoutAnchors(doc, parent.items[index] as YAMLMap);
      if (index === 0) copy.commentBefore = joinComments(parent.commentBefore, copy.commentBefore);
      reissueStepNode(copy, () => edit.newId);
      const steps = new YAMLSeq();
      steps.items.push(copy);
      const flow = new YAMLMap();
      flow.set("name", plainScalar(edit.name));
      flow.set("steps", steps);
      at.flows.items.push(flow);
      return;
    }
    case "renameFlow": {
      const flow = findMixFlows(doc)?.flows.items[edit.index];
      if (!isMap(flow)) return;
      const old = flow.get("name", true);
      const name = plainScalar(edit.name);
      name.commentBefore = old?.commentBefore;
      name.comment = old?.comment;
      flow.set("name", name);
      return;
    }
    case "moveFlow": {
      const at = findMixFlows(doc);
      if (at === null) return;
      pinFirstComment(at.flows);
      const [flow] = at.flows.items.splice(edit.index, 1);
      at.flows.items.splice(edit.toIndex, 0, flow);
      return;
    }
    case "removeFlow": {
      const at = findMixFlows(doc);
      if (at === null) return;
      pinFirstComment(at.flows);
      const [flow] = at.flows.items.splice(edit.index, 1);
      // 마지막 흐름이었으면 `pruneEmptyFlows`가 이 주석을 뒤 스텝으로 옮긴다.
      moveTailComment(at.flows, edit.index, flowSteps(flow)?.comment);
      return;
    }
    case "dissolveMix": {
      const at = findMixFlows(doc);
      if (at === null) return;
      const { top, index, flows } = at;
      top.items.splice(index, 1);
      let next = index;
      let tail: string | undefined;
      for (const flow of flows.items) {
        const steps = flowSteps(flow);
        if (steps === null) continue;
        pinFirstComment(steps);
        for (const step of steps.items) {
          if (isMap(step) && edit.skipIds.includes(String(step.get("id")))) continue;
          top.items.splice(next, 0, step);
          moveTailComment(top, next, tail);
          tail = undefined;
          next++;
        }
        tail = joinComments(tail, steps.comment);
      }
      moveTailComment(top, next, joinComments(tail, flows.comment));
      return;
    }
    case "pruneEmptyFlows": {
      const at = findMixFlows(doc);
      if (at === null) return;
      const { top, index, flows } = at;
      for (let i = flows.items.length - 1; i >= 0; i--) {
        const steps = flowSteps(flows.items[i]);
        if (steps === null || steps.items.length > 0) continue;
        pinFirstComment(flows);
        flows.items.splice(i, 1);
        moveTailComment(flows, i, steps.comment);
      }
      if (flows.items.length > 0) return;
      top.items.splice(index, 1);
      moveTailComment(top, index, flows.comment);
      return;
    }
  }
}

/** 맨 위의 흐름 나누기와 그 흐름 목록. */
function findMixFlows(doc: Document): { top: YAMLSeq; index: number; flows: YAMLSeq } | null {
  const top = doc.getIn(["steps"]);
  if (!isSeq(top)) return null;
  const index = top.items.findIndex((s) => isMap(s) && s.get("type") === "mix");
  const mix = top.items[index];
  const flows = isMap(mix) ? mix.get("flows") : null;
  return isSeq(flows) ? { top, index, flows } : null;
}

function flowSteps(flow: unknown): YAMLSeq | null {
  const steps = isMap(flow) ? flow.get("steps") : null;
  return isSeq(steps) ? steps : null;
}

/** `["steps", i, "flows", j, "steps"]`인가. */
function isFlowStepsPath(path: ReadonlyArray<string | number>): boolean {
  return path.length === 5 && path[0] === "steps" && path[2] === "flows";
}

function joinComments(...parts: Array<string | null | undefined>): string | undefined {
  return parts.filter((p) => p).join("\n") || undefined;
}

/** `yaml`은 첫 항목 위 주석을 목록에 붙인다. 첫 항목 노드로 옮겨 그 항목을 따라다니게 한다. */
function pinFirstComment(seq: YAMLSeq): void {
  const first = seq.items[0];
  if (!seq.commentBefore || !isNode(first)) return;
  first.commentBefore = joinComments(seq.commentBefore, first.commentBefore);
  seq.commentBefore = undefined;
}

/** 흐름의 스텝 목록에만 `pinFirstComment` — 다른 목록에 하면 흐름 나누기가 없는 시나리오의 YAML이 바뀐다. */
function pinFlowComment(doc: Document, seqPath: ReadonlyArray<string | number>): void {
  if (isFlowStepsPath(seqPath)) pinFirstComment(doc.getIn(seqPath) as YAMLSeq);
}

/** 없어진 목록의 꼬리 주석을 `seq`의 `at`번째 항목 위로(없으면 `seq`의 꼬리로) 옮긴다. `yaml`은 꼬리
 *  주석에 이어지는 바깥 항목의 주석까지 안쪽 목록에 붙이므로, 버리면 남은 스텝의 주석도 사라진다. */
function moveTailComment(seq: YAMLSeq, at: number, text: string | null | undefined): void {
  if (!text) return;
  const next = seq.items[at];
  if (isNode(next)) next.commentBefore = joinComments(text, next.commentBefore);
  else seq.comment = joinComments(text, seq.comment);
}

/** 노드 사본(주석 포함). 별칭은 가리키는 값으로 풀고 앵커는 뗀다 — 사본이 앵커보다 앞에 놓이면
 *  별칭을 읽을 수 없고, 같은 앵커가 둘이면 뒤 별칭이 사본을 가리킨다. 별칭은 문서에 있는 원본 노드로
 *  푼다 — 사본의 별칭으로 풀면 자리를 몰라 같은 이름의 마지막 앵커를 고른다. */
function cloneWithoutAnchors<T extends Node>(doc: Document, node: T): T {
  const targets: Array<Node | undefined> = [];
  visit(node, {
    Alias: (_key, alias) => {
      targets.push(alias.resolve(doc));
    },
  });
  const copy = node.clone() as T;
  let next = 0;
  visit(copy, {
    Alias: () => {
      const target = targets[next++];
      return target && cloneWithoutAnchors(doc, target);
    },
    Node: (_key, n) => {
      if (!isAlias(n)) delete n.anchor;
    },
  });
  return copy;
}

// `body`도 가진 항목은 상태 줄이 아니다(모델이 거절하는 꼴 — 상태 단추가 지우지 않게).
const isStatusNode = (n: unknown): boolean => isMap(n) && n.has("status") && !n.has("body");
const isBodyNode = (n: unknown): boolean => isMap(n) && n.has("body");

/** 상태 코드 줄 하나의 노드 — 코드 하나는 숫자, 여럿은 flow 목록, any는 평문. */
function statusItemNode(doc: Document, l: StatusLine): Node {
  const node = doc.createNode({
    status: l.kind === "status_any" ? "any" : l.codes.length === 1 ? l.codes[0] : l.codes,
  });
  if (l.kind === "status" && l.codes.length > 1 && isMap(node)) {
    const list = node.get("status", true);
    if (isSeq(list)) list.flow = true;
  }
  return node;
}

/** `assert` 목록 통째(상태 줄만) — 지운 옛 setStepAssert와 같은 노드. */
function statusSeqNode(doc: Document, lines: ReadonlyArray<StatusLine>): Node {
  const arr = lines.map((a) => ({
    status: a.kind === "status_any" ? "any" : a.codes.length === 1 ? a.codes[0] : a.codes,
  }));
  const node = doc.createNode(arr);
  if (isSeq(node)) {
    node.items.forEach((item, i) => {
      const a = lines[i];
      if (!isMap(item) || a.kind !== "status" || a.codes.length === 1) return;
      const list = item.get("status", true);
      if (isSeq(list)) list.flow = true;
    });
  }
  return node;
}

function quoted(text: string): Scalar {
  const s = new Scalar(text);
  s.type = Scalar.QUOTE_DOUBLE;
  return s;
}

/** 본문 줄 노드: 블록 항목 `body:` 아래 flow map. 키 순서 path, op, value, ignore_case, trim.
 *  값 글자는 늘 큰따옴표(UI `yaml`은 따옴표 없는 `0001`을 숫자로 읽는다), 경로는 `$`·`.`·낱말
 *  글자뿐이면 평문, 아니면 큰따옴표. `false`·빈 경로는 쓰지 않는다. */
function bodyCheckNode(line: BodyLine): YAMLMap {
  const inner = new YAMLMap();
  inner.flow = true;
  if (line.path !== undefined && line.path !== "") {
    inner.set("path", /^\$[.\w]*$/.test(line.path) ? plainScalar(line.path) : quoted(line.path));
  }
  inner.set("op", plainScalar(line.op));
  const value = (v: unknown): unknown =>
    typeof v === "string" ? quoted(v) : typeof v === "number" ? quoted(String(v)) : v;
  if (Array.isArray(line.value)) {
    const list = new YAMLSeq();
    list.flow = true;
    list.items = line.value.map(value);
    inner.set("value", list);
  } else if (line.value !== undefined) {
    inner.set("value", value(line.value));
  }
  if (line.ignore_case === true) inner.set("ignore_case", true);
  if (line.trim === true) inner.set("trim", true);
  const outer = new YAMLMap();
  outer.set("body", inner);
  return outer;
}

/** Create a PLAIN (unquoted) scalar to avoid inheriting the original node's quote style. */
function plainScalar(value: string): Scalar {
  const s = new Scalar(value);
  s.type = Scalar.PLAIN;
  return s;
}

/** parallel 노드가 있을 수 있는 자리 — 맨 위와 흐름 바로 아래의 스텝 맵. */
function parallelNodeCandidates(steps: unknown): YAMLMap[] {
  if (!isSeq(steps)) return [];
  const out: YAMLMap[] = [];
  for (const node of steps.items) {
    if (!isMap(node)) continue;
    out.push(node);
    const flows = node.get("flows");
    if (isSeq(flows))
      for (const f of flows.items)
        if (isMap(f)) out.push(...parallelNodeCandidates(f.get("steps")));
  }
  return out;
}

// extract[].var를 구조적으로만 rename — 스텝 트리를 searchSeq처럼 하강(loop do / if
// then·elif[].then·else / parallel branches[].steps / mix flows[].steps). 헤더/URL이 우연히 oldName과
// 같아도 건드리지 않는다(bare-scalar-any-match 금지, ui/CLAUDE.md "id 키 일괄 교체" 클래스).
function renameExtractVars(steps: unknown, oldName: string, newName: string): void {
  if (!isSeq(steps)) return;
  for (const item of steps.items) {
    if (!isMap(item)) continue;
    const extract = item.get("extract");
    if (isSeq(extract)) {
      for (const ex of extract.items) {
        if (!isMap(ex)) continue;
        const v = ex.get("var", true); // Scalar 노드(YAMLMap.get keepScalar)
        if (isScalar(v) && v.value === oldName) v.value = newName;
      }
    }
    renameExtractVars(item.get("do"), oldName, newName);
    renameExtractVars(item.get("then"), oldName, newName);
    renameExtractVars(item.get("else"), oldName, newName);
    const elif = item.get("elif");
    if (isSeq(elif))
      for (const eb of elif.items)
        if (isMap(eb)) renameExtractVars(eb.get("then"), oldName, newName);
    const branches = item.get("branches");
    if (isSeq(branches))
      for (const br of branches.items)
        if (isMap(br)) renameExtractVars(br.get("steps"), oldName, newName);
    const flows = item.get("flows");
    if (isSeq(flows))
      for (const f of flows.items)
        if (isMap(f)) renameExtractVars(f.get("steps"), oldName, newName);
  }
}

// 정규식 특수문자 이스케이프 (변수명은 `[^\s{}:]+`라 `.` 등 포함 가능).
function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Doc path (relative to the if step) for a branch body. */
function branchPath(branch: BranchSel): Array<string | number> {
  if (branch.kind === "then") return ["then"];
  if (branch.kind === "else") return ["else"];
  return ["elif", branch.index, "then"];
}

// 밴드 키 → doc 경로 (dropRules bandKey 계약과 1:1 — "do"/"then"/"else"/
// "elif_{i}"(0-based)/"branch_{i}"/"flow_{i}"; parentId null = 최상위 steps).
function bandSeqPath(
  doc: Document,
  parentId: string | null,
  band: string,
): Array<string | number> | null {
  if (parentId === null && band === "setup") return ["setup", "steps"];
  if (parentId === null) return ["steps"];
  const p = findStepPath(doc, parentId);
  if (p === null) return null;
  if (band === "do" || band === "then" || band === "else") return [...p, band];
  const elif = /^elif_(\d+)$/.exec(band);
  if (elif) return [...p, "elif", Number(elif[1]), "then"];
  const br = /^branch_(\d+)$/.exec(band);
  if (br) return [...p, "branches", Number(br[1]), "steps"];
  const flow = /^flow_(\d+)$/.exec(band);
  if (flow) {
    const at = [...p, "flows", Number(flow[1])];
    return doc.hasIn(at) ? [...at, "steps"] : null;
  }
  return null;
}

// Build a plain JS condition tree for doc.createNode, omitting `right` for the
// `exists`/`empty` ops (the engine serializes Compare without it for those) and
// keeping `right: ""` visible for the other ops so the field stays editable.
function cleanCond(c: Condition): unknown {
  if ("all" in c) return { all: c.all.map(cleanCond) };
  if ("any" in c) return { any: c.any.map(cleanCond) };
  const out: Record<string, unknown> = { left: c.left, op: c.op };
  if (c.op !== "exists" && c.op !== "empty") out.right = c.right ?? "";
  return out;
}

// Tree-aware step locator: recursively searches top-level steps, loop `do` bodies,
// and if branches (then / elif[].then / else). Returns the full doc path or null.
// Callers no-op on null (stale stepIds can arrive after a step is removed).
function findStepPath(doc: Document, stepId: string): Array<string | number> | null {
  return (
    searchSeq(doc.getIn(["setup", "steps"]), ["setup", "steps"], stepId) ??
    searchSeq(doc.getIn(["steps"]), ["steps"], stepId)
  );
}

// 새 http 스텝의 기본 노드(GET /, 상태 코드 검사 없음 — 엔진이 400 이상을 오류로 센다) — addStep·addSetupStep 공통.
function defaultHttpStepNode(doc: Document, id: string, name: string): unknown {
  return doc.createNode({
    id,
    name,
    type: "http",
    request: { method: "GET", url: "/" },
  });
}

function dropEmptySetup(doc: Document): void {
  const seq = doc.getIn(["setup", "steps"]);
  if (isSeq(seq) && seq.items.length === 0) doc.deleteIn(["setup"]);
}

// `setup.steps` seq를 block 표기로 보장해 돌려준다. 없으면 루트 맵의 `steps` 키 앞에 만든다.
function ensureSetupSeq(doc: Document): YAMLSeq {
  const root = doc.contents;
  if (!isMap(root)) throw new Error("scenario root must be a map");
  const existing: unknown = root.get("setup", true);
  let setup: YAMLMap;
  if (isMap(existing)) {
    setup = existing;
  } else {
    const at = root.items.findIndex((p) => isScalar(p.key) && p.key.value === "setup");
    if (at >= 0) root.items.splice(at, 1);
    const stepsAt = root.items.findIndex((p) => isScalar(p.key) && p.key.value === "steps");
    setup = new YAMLMap();
    root.items.splice(
      stepsAt >= 0 ? stepsAt : root.items.length,
      0,
      doc.createPair("setup", setup),
    );
  }
  setup.flow = false;
  let seq: unknown = setup.get("steps", true);
  if (!isSeq(seq)) {
    seq = new YAMLSeq();
    setup.set("steps", seq);
  }
  const out = seq as YAMLSeq;
  out.flow = false;
  return out;
}

function searchSeq(
  seq: unknown,
  basePath: ReadonlyArray<string | number>,
  stepId: string,
): Array<string | number> | null {
  if (!isSeq(seq)) return null;
  for (let i = 0; i < seq.items.length; i++) {
    const item = seq.items[i] as Node;
    if (!isMap(item)) continue;
    const path = [...basePath, i];
    if (item.get("id") === stepId) return path;
    const inLoop = searchSeq(item.get("do"), [...path, "do"], stepId);
    if (inLoop) return inLoop;
    const inThen = searchSeq(item.get("then"), [...path, "then"], stepId);
    if (inThen) return inThen;
    const inElse = searchSeq(item.get("else"), [...path, "else"], stepId);
    if (inElse) return inElse;
    const elif = item.get("elif");
    if (isSeq(elif)) {
      for (let j = 0; j < elif.items.length; j++) {
        const eb = elif.items[j] as Node;
        if (!isMap(eb)) continue;
        const inElif = searchSeq(eb.get("then"), [...path, "elif", j, "then"], stepId);
        if (inElif) return inElif;
      }
    }
    const branches = item.get("branches");
    if (isSeq(branches)) {
      for (let j = 0; j < branches.items.length; j++) {
        const br = branches.items[j] as Node;
        if (!isMap(br)) continue;
        const inBr = searchSeq(br.get("steps"), [...path, "branches", j, "steps"], stepId);
        if (inBr) return inBr;
      }
    }
    const flows = item.get("flows");
    if (isSeq(flows)) {
      for (let j = 0; j < flows.items.length; j++) {
        const f = flows.items[j] as Node;
        if (!isMap(f)) continue;
        const inFlow = searchSeq(f.get("steps"), [...path, "flows", j, "steps"], stepId);
        if (inFlow) return inFlow;
      }
    }
  }
  return null;
}

// 빈 flow 컬렉션(`steps: []`·`variables: {}`)에 첫 항목을 그대로 넣으면 그 아래 전체가 flow 표기로
// 쓰인다(스텝 하나가 `[ { id: …, request: { … } } ]`). 채우기 직전에 block 표기로 돌린다.
function ensureMap(doc: Document, path: ReadonlyArray<string | number>): void {
  const cur = doc.getIn(path);
  if (!isMap(cur)) {
    doc.setIn(path, new YAMLMap());
  } else if (cur.items.length === 0) {
    cur.flow = false;
  }
}

function ensureSeq(doc: Document, path: ReadonlyArray<string | number>): void {
  const cur = doc.getIn(path);
  if (!isSeq(cur)) {
    doc.setIn(path, new YAMLSeq());
  } else if (cur.items.length === 0) {
    cur.flow = false;
  }
}

// Convert the doc's plain JS into the shape ScenarioModel expects:
//   - pass `extract` through (Slice 4 — wired in normalizeStep)
//   - convert `assert: [{status: 200}, ...]` → [{kind:"status", code:200}]
//   - convert `body: {json|form|raw: value}` → {kind:"json"|"form"|"raw", value}
//   - apply defaults that the Rust side has but YAML may omit (cookie_jar)
function normalizeForModel(input: unknown): unknown {
  if (typeof input !== "object" || input === null) return input;
  const src = input as Record<string, unknown>;
  const out: Record<string, unknown> = {
    version: src.version,
    name: src.name,
    cookie_jar: src.cookie_jar ?? "auto",
    variables: src.variables ?? {},
    // 루트 allowlist다 — 새 최상위 키는 여기를 통과시켜야 Zod가 본다(없으면 write-only).
    default_think_time: src.default_think_time,
    notes: src.notes,
    steps: Array.isArray(src.steps) ? src.steps.map(normalizeStep) : [],
  };
  if (src.setup !== undefined && src.setup !== null) out.setup = normalizeSetup(src.setup);
  return out;
}

// setup은 steps가 배열일 때만 스텝을 정규화한다 — `setup: {}`·모르는 키는 그대로 넘겨 Zod가 거절한다.
function normalizeSetup(setup: unknown): unknown {
  if (typeof setup !== "object" || setup === null || Array.isArray(setup)) return setup;
  const src = setup as Record<string, unknown>;
  if (!Array.isArray(src.steps)) return setup;
  return { ...src, steps: src.steps.map(normalizeStep) };
}

function normalizeStep(s: unknown): unknown {
  if (typeof s !== "object" || s === null) return s;
  const src = s as Record<string, unknown>;
  if (src.type === "loop") {
    return {
      id: src.id,
      name: src.name,
      type: "loop",
      repeat: src.repeat,
      do: Array.isArray(src.do) ? src.do.map(normalizeStep) : [],
      ...(src.while !== undefined ? { while: src.while } : {}),
      ...(src.keep_think !== undefined ? { keep_think: src.keep_think } : {}),
    };
  }
  if (src.type === "if") {
    return {
      id: src.id,
      name: src.name,
      type: "if",
      cond: src.cond, // shape already matches ConditionModel — passthrough
      then: Array.isArray(src.then) ? src.then.map(normalizeStep) : [],
      elif: Array.isArray(src.elif) ? src.elif.map(normalizeElif) : [],
      else: Array.isArray(src.else) ? src.else.map(normalizeStep) : [],
    };
  }
  if (src.type === "mix") {
    // 모르는 키는 그대로 넘겨 Zod가 거절한다(setup과 같은 꼴).
    return { ...src, flows: Array.isArray(src.flows) ? src.flows.map(normalizeFlow) : src.flows };
  }
  if (src.type === "parallel") {
    return {
      id: src.id,
      name: src.name,
      type: "parallel",
      branches: Array.isArray(src.branches) ? src.branches.map(normalizeBranch) : [],
    };
  }
  const request =
    typeof src.request === "object" && src.request !== null
      ? normalizeRequest(src.request as Record<string, unknown>)
      : src.request;
  const assert = Array.isArray(src.assert) ? src.assert.map(normalizeAssertion) : [];
  const extract = Array.isArray(src.extract) ? src.extract : [];
  return {
    id: src.id,
    name: src.name,
    type: src.type,
    request,
    assert,
    extract,
    ...(src.timeout_seconds != null ? { timeout_seconds: src.timeout_seconds } : {}),
    ...(src.think_time != null ? { think_time: src.think_time } : {}),
    ...(src.response_charset != null ? { response_charset: src.response_charset } : {}),
    ...(src.failure_fields != null
      ? { failure_fields: normalizeFailureFields(src.failure_fields) }
      : {}),
  };
}

// 엔진은 `message`가 `Option` + `#[serde(default)]`라 `message:`(값 없음)·`null`을 「메시지 칸 없음」으로
// 받는다 — 모델에서도 키를 뺀다(문서 글자는 그대로라 왕복은 바뀌지 않는다). 다른 모양은 그대로 넘겨
// Zod가 판정한다.
function normalizeFailureFields(ff: unknown): unknown {
  if (typeof ff !== "object" || ff === null || Array.isArray(ff)) return ff;
  const rec = ff as Record<string, unknown>;
  if (!("message" in rec) || rec.message != null) return ff;
  const rest = { ...rec };
  delete rest.message;
  return rest;
}

function normalizeElif(e: unknown): unknown {
  if (typeof e !== "object" || e === null) return e;
  const src = e as Record<string, unknown>;
  return {
    cond: src.cond,
    then: Array.isArray(src.then) ? src.then.map(normalizeStep) : [],
  };
}

function normalizeFlow(f: unknown): unknown {
  if (typeof f !== "object" || f === null) return f;
  const src = f as Record<string, unknown>;
  return { ...src, steps: Array.isArray(src.steps) ? src.steps.map(normalizeStep) : src.steps };
}

function normalizeBranch(b: unknown): unknown {
  if (typeof b !== "object" || b === null) return b;
  const src = b as Record<string, unknown>;
  return {
    name: src.name,
    steps: Array.isArray(src.steps) ? src.steps.map(normalizeStep) : [],
  };
}

function normalizeRequest(r: Record<string, unknown>): unknown {
  const body = r.body === undefined || r.body === null ? undefined : normalizeBody(r.body);
  return {
    method: r.method,
    url: r.url,
    headers: r.headers ?? {},
    ...(body === undefined ? {} : { body }),
    ...(r.disabled === undefined || r.disabled === null ? {} : { disabled: r.disabled }),
  };
}

function normalizeBody(b: unknown): unknown {
  if (typeof b !== "object" || b === null) return b;
  const src = b as Record<string, unknown>;
  if ("json" in src) return { kind: "json", value: src.json };
  if ("form" in src) return { kind: "form", value: src.form };
  if ("raw" in src) return { kind: "raw", value: src.raw };
  return b;
}

// 크다·작다 비교만 숫자 값을 받는다 — 그 글자로 담는다(엔진 `value_text`와 같다).
const ORDER_OPS = new Set(["gt", "gte", "lt", "lte"]);

function normalizeAssertion(a: unknown): unknown {
  if (typeof a !== "object" || a === null) return a;
  const src = a as Record<string, unknown>;
  if ("body" in src) {
    const b = src.body;
    if (typeof b !== "object" || b === null || Array.isArray(b)) return { kind: "body" };
    const { kind, ...rest } = b as Record<string, unknown>;
    const out: Record<string, unknown> = { kind: "body", ...rest };
    // 엔진은 `kind` 키를 모른다 — 조용히 먹지 말고 모르는 키로 드러낸다.
    if (kind !== undefined) out["body.kind"] = kind;
    // 한 항목에 `body` 말고 다른 키(`status` 등)가 있으면 엔진은 거절한다 — 조용히 버리지 말고
    // 모르는 키로 실어 strict 모델이 거절하게 한다(안쪽 키와 겹치면 `assert.` 접두).
    for (const [k, v] of Object.entries(src)) {
      if (k === "body") continue;
      out[k in out ? `assert.${k}` : k] = v;
    }
    if (ORDER_OPS.has(String(rest.op))) {
      const num = (v: unknown): unknown => (typeof v === "number" ? String(v) : v);
      out.value = Array.isArray(rest.value) ? rest.value.map(num) : num(rest.value);
      if (!("value" in rest)) delete out.value;
    }
    return out;
  }
  if ("status" in src) {
    const s = src.status;
    if (s === "any") return { kind: "status_any" };
    if (typeof s === "number") return { kind: "status", codes: [s] };
    if (Array.isArray(s)) return { kind: "status", codes: s };
    return { kind: "status", codes: s };
  }
  return a;
}

// ── 스텝 템플릿 (ADR-0036) ──────────────────────────────────────────────

export type StepsFragmentResult = { steps: Step[] } | { error: string };

/** 템플릿 steps_yaml(스텝 배열 YAML) → Zod 검증된 Step[] (strict-UI 게이트).
 *  와이어 모양 ≠ 모델 모양(assert/body) — normalizeStep 파이프라인 경유 필수:
 *  z.array(StepModel).parse(YAML.parse(...)) 직행은 assert/body 있는 모든 템플릿에서
 *  거짓 불통한다 (spec §5.2). */
export function parseStepsFragment(yamlText: string): StepsFragmentResult {
  let doc: Document.Parsed;
  try {
    doc = parseDocument(yamlText, { prettyErrors: true });
  } catch (e) {
    return { error: (e as Error).message };
  }
  if (doc.errors.length > 0) {
    return { error: doc.errors.map((e) => e.message).join("; ") };
  }
  const js = doc.toJS({ maxAliasCount: 100 });
  if (!Array.isArray(js)) return { error: "steps must be a YAML list" };
  const parsed = z.array(StepModel).min(1).safeParse(js.map(normalizeStep));
  if (!parsed.success) {
    return {
      error: parsed.error.issues.map((i) => `${i.path.join(".")}: ${i.message}`).join("; "),
    };
  }
  return { steps: parsed.data };
}

/** 체크된 최상위 스텝 노드를 스텝 배열 YAML로 직렬화 (저장 흐름, spec §5.1).
 *  소스 doc의 노드를 새 Document에 공유시킨 뒤 즉시 직렬화-폐기하므로 안전하고,
 *  노드에 붙은 주석이 그대로 따라온다 (renameScenarioYaml과 같은 Document API 접근). */
export function extractStepsYaml(doc: Document, indices: ReadonlyArray<number>): string {
  const steps = doc.getIn(["steps"]);
  const seq = new YAMLSeq();
  if (isSeq(steps)) {
    for (const i of indices) {
      const item = steps.items[i];
      if (item !== undefined) seq.items.push(item);
    }
  }
  const frag = new Document();
  frag.contents = seq;
  return String(frag);
}

/** 삽입 직전 fragment의 모든 스텝 id를 구조-인지 walk로 재발급, 첫 스텝 id 반환.
 *  ⚠ "모든 id 키 일괄 교체" 금지 — request.headers에 `id`라는 헤더 키가 있으면
 *  오염된다. 스텝 맵의 top-level id만, 컨테이너는 do/then·elif[].then·else/
 *  branches[].steps·flows[].steps로만 하강 (spec §5.2). 모델 객체가 아니라 노드 레벨인 이유 = 주석 보존. */
export function reissueStepIdsInFragment(doc: Document, genId: () => string): string | null {
  const root = doc.contents;
  if (!isSeq(root)) return null;
  let firstId: string | null = null;
  for (const item of root.items) {
    const id = reissueStepNode(item, genId);
    if (firstId === null) firstId = id;
  }
  return firstId;
}

function reissueStepNode(node: unknown, genId: () => string): string | null {
  if (!isMap(node)) return null;
  const id = genId();
  node.set("id", plainScalar(id));
  const type = node.get("type");
  if (type === "loop") {
    reissueSeq(node.get("do"), genId);
  } else if (type === "if") {
    reissueSeq(node.get("then"), genId);
    reissueSeq(node.get("else"), genId);
    const elif = node.get("elif");
    if (isSeq(elif)) {
      for (const eb of elif.items) {
        if (isMap(eb)) reissueSeq(eb.get("then"), genId);
      }
    }
  } else if (type === "parallel") {
    const branches = node.get("branches");
    if (isSeq(branches)) {
      for (const br of branches.items) {
        if (isMap(br)) reissueSeq(br.get("steps"), genId);
      }
    }
  } else if (type === "mix") {
    const flows = node.get("flows");
    if (isSeq(flows)) {
      for (const f of flows.items) {
        if (isMap(f)) reissueSeq(f.get("steps"), genId);
      }
    }
  }
  return id;
}

function reissueSeq(seq: unknown, genId: () => string): void {
  if (!isSeq(seq)) return;
  for (const item of seq.items) reissueStepNode(item, genId);
}

export type PreparedInsertion =
  | { ok: true; preparedYaml: string; firstId: string; steps: Step[] }
  | { ok: false; error: string };

/** 삽입 파이프라인 1–3 (spec §5.2): 문법 파싱 → id 재발급 → Zod 게이트.
 *  게이트가 재발급 *뒤*인 이유: StepModel.id는 ULID regex 강제라, 재발급으로
 *  무관해질 야생 id(curl 생성 비-ULID)를 먼저 거부하면 §4.3(서버 id 불검증)과 모순. */
export function prepareTemplateInsertion(
  stepsYaml: string,
  genId: () => string,
): PreparedInsertion {
  let doc: Document.Parsed;
  try {
    doc = parseDocument(stepsYaml, { prettyErrors: true });
  } catch (e) {
    return { ok: false, error: (e as Error).message };
  }
  if (doc.errors.length > 0) {
    return { ok: false, error: doc.errors.map((e) => e.message).join("; ") };
  }
  const firstId = reissueStepIdsInFragment(doc, genId);
  if (firstId === null) return { ok: false, error: "empty template" };
  const preparedYaml = serializeDoc(doc);
  const gate = parseStepsFragment(preparedYaml);
  if ("error" in gate) return { ok: false, error: gate.error };
  return { ok: true, preparedYaml, firstId, steps: gate.steps };
}
