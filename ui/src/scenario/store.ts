import { create } from "zustand";
import type { StoreApi } from "zustand";
import { Document } from "yaml";
import {
  type Extract,
  type BodyLine,
  type FailureFields,
  type StatusLine,
  type Scenario,
  type Condition,
  type ThinkTime,
  findStepById,
  allSteps,
  flattenHttpSteps,
  isParallelStep,
  isSetupStep,
  isInMix,
  topAncestorIndex,
} from "./model";
import { newStepId } from "./ulid";
import { applyEdit, parseScenarioDoc, serializeDoc, type Edit, type BranchSel } from "./yamlDoc";
import type { GenSpec } from "./genVars";
import { bodyDraftIssue, bodyLines, opValueKind } from "./bodyCheck";
import { resolveDraft, type FailureFieldsDraft } from "./failureFields";
import {
  collectProducedVars,
  collectNamespacedProducers,
  parallelExtractNames,
  buildVarRefIndex,
  flatProducerNames,
  collectBranchInternalRefs,
} from "./scanVars";

export type RenameVarError = "self" | "invalid" | "shadow" | "collision";

const STARTER_YAML = `version: 1
name: "Untitled"
cookie_jar: auto
variables: {}
steps: []
`;

export interface ScenarioEditorState {
  doc: Document | null;
  model: Scenario | null;
  yamlText: string;
  yamlError: string | null;

  selectedStepId: string | null;
  pendingYamlText: string | null;
  /** 성공 rename(renameVariable/renameParallelVar)마다 +1 — 와이어 무접촉, Inspector가
   *  이 값을 dep/resetKey에 넣어 재선택 없이 열린 스텝의 header/JSON-body/extract
   *  draft를 실시간 재시드(#5). 실패/no-op(shadow·collision·self 등)는 미증가. */
  renameEpoch: number;
  /** test-run이 진짜로 성공(ok && !truncated)할 때마다 +1 — 와이어 무접촉, localStorage
   *  기반 신뢰 배지(Task 5)가 이 값을 dep에 넣어 재선택 없이 재조회한다(localStorage
   *  write는 React를 통지하지 않으므로 반응성은 이 카운터가 대신 짊어진다). */
  testRunEpoch: number;
  /** 본문 검사 줄 초안(YAML에 아직 쓰지 않은 편집) — 키 `${stepId}:${index}`(index = 그 스텝 본문
   *  줄 중 0부터, 새 줄은 본문 줄 개수). 화면은 초안이 올바를 때만 `setStepBodyCheck`로 쓴다.
   *  `loadFromString`은 모두, YAML 패널 편집은 그 스텝의 본문 줄이 바뀐 초안을, 스텝이 지워지면
   *  그 스텝 초안을 버린다. */
  bodyDrafts: Record<string, BodyLine>;
  /** 실패 응답 칸 초안(스텝 id → 글자) — YAML과 다르게 보여야 하는 글자만(코드 칸 빔·잘못된 경로).
   *  스텝을 바꿔도 남는다. 스텝이 지워지거나 준비 스텝이 되거나 그 스텝의 `failure_fields`가
   *  YAML 창에서 바뀌면 버린다. */
  failureFieldDrafts: Record<string, FailureFieldsDraft>;
  /** 아직 건드리지 않은 초안의 키(「+ 본문 검사 추가」 직후의 빈 줄) — `bodyDraftIssues()`가 세지
   *  않는다(빨간 줄 없이 단추만 회색이 되는 일 방지). 한 번 건드리면 빠진다. */
  untouchedBodyDrafts: Record<string, true>;

  loadFromString(yaml: string): void;
  resetEmpty(): void;

  // Edit ops (mirror Edit variants)
  setName(value: string): void;
  setCookieJar(value: "auto" | "off"): void;
  /** 시나리오 기본 think time(모든 http 스텝이 상속; parallel 분기 제외). undefined → 키 제거. */
  setDefaultThinkTime(value: ThinkTime | undefined): void;
  /** 공유 메모(운반-전용 notes). undefined → 키 제거. */
  setNotes(value: string | undefined): void;
  /** 여러 http 스텝의 think_time을 한 트랜잭션으로 설정/삭제(현황판 일괄 액션). */
  setStepsThinkTime(stepIds: ReadonlyArray<string>, value: ThinkTime | undefined): void;
  setVariable(key: string, value: string): void;
  /** 변수를 생성기(GenSpec)로 선언 — 기존 스칼라/생성기 값을 맵으로 교체(스칼라↔맵 편집 경로). */
  setVariableGen(key: string, spec: GenSpec): void;
  removeVariable(key: string): void;
  /** flat 변수(선언·비-parallel extract) rename. 선언 키 + 모든 extract.var + 모든
   *  {{old}} 참조(cast 보존) + 조건 오퍼랜드를 트랜잭셔널로 재작성. 실패 시 no-op +
   *  에러코드 반환(null=성공·커밋됨). yamlError·shadow·충돌·불법 newName에서 no-op. */
  renameVariable(oldName: string, newName: string): RenameVarError | null;
  /** parallel-분기 extract 변수(non-shadow) rename. 이름이 branchName인 모든 branch의
   *  extract.var + 분기 내부 bare {{old}} + 다운스트림 {{branch.old}}를 트랜잭셔널 재작성.
   *  yamlError·shadow·충돌·불법 newName·self에서 no-op + 에러코드(null=성공·커밋됨). */
  renameParallelVar(branchName: string, oldName: string, newName: string): RenameVarError | null;
  addStep(name: string): string | null; // returns new id (null when yamlError)
  addSetupStep(name: string): string | null; // 준비 구획 끝에 http 스텝 추가 (null when yamlError)
  addLoopStep(name: string): string | null; // returns new loop id
  addStepInLoop(loopId: string, name: string): string | null; // returns new child id
  setLoopRepeat(loopId: string, repeat: number | undefined): void;
  setLoopWhile(loopId: string, cond: Condition | undefined): void;
  setLoopKeepThink(loopId: string, keep: boolean): void;
  addIfStep(name: string): string | null; // returns new if id
  setIfCond(ifId: string, cond: Condition): void;
  setElifCond(ifId: string, index: number, cond: Condition): void;
  addStepInBranch(ifId: string, branch: BranchSel, name: string): string | null; // returns child id
  addLoopInBranch(ifId: string, branch: BranchSel, name: string): string | null; // returns new loop id
  addIfInLoop(loopId: string, name: string): string | null; // returns new if id
  addElif(ifId: string): void;
  removeElif(ifId: string, index: number): void;
  addParallelStep(name: string): string | null; // returns new parallel id
  addBranch(parallelId: string): void;
  removeBranch(parallelId: string, index: number): void;
  addStepInParallelBranch(parallelId: string, branchIndex: number, name: string): string | null; // returns new child id
  setBranchName(parallelId: string, branchIndex: number, name: string): void;
  removeStep(stepId: string): void;
  moveStep(stepId: string, toIndex: number): void;
  reparentStep(
    stepId: string,
    target: { parentId: string | null; band: string; index: number },
  ): void;
  /** 최상위 http 스텝을 준비/본 구획 사이로 옮긴다(끝에 붙음). 선택은 그대로. */
  moveStepToSection(stepId: string, to: "setup" | "steps"): void;
  setStepField(stepId: string, path: ReadonlyArray<string>, value: unknown): void;
  /** 상태 코드 줄만 바꾼다 — 본문 검사 줄 노드(주석 포함)는 그대로. */
  setStepStatusLines(stepId: string, lines: ReadonlyArray<StatusLine>): void;
  /** 본문 검사 줄 `index`번째를 쓰거나(`index === 개수`면 덧붙임) `null`이면 지운다. 지우면 그
   *  스텝의 다른 초안을 모두 버린다(줄 번호가 밀려 키가 다른 줄을 가리키게 되므로). */
  setStepBodyCheck(stepId: string, index: number, line: BodyLine | null): void;
  /** 실패 응답 칸 쓰기(`null`이면 지움). 잠금(yamlError)이면 아무 일 없음. */
  setStepFailureFields(stepId: string, fields: FailureFields | null): void;
  /** 실패 응답 칸 입력이 바뀔 때마다 부른다 — 초안을 판정해 쓰거나(write)·지우거나(clear/code_empty)·
   *  초안만 둔다(invalid). 잠금이면 아무 일 없다. */
  editFailureFields(stepId: string, next: FailureFieldsDraft): void;
  /** 그 스텝의 초안을 늘 버리고, 칸이 있으면 지운다(`모으지 않기`·`칸 지우기`). */
  clearFailureFields(stepId: string): void;
  /** 잘못된 경로가 든 실패 응답 칸 초안의 스텝 id — 넣은 순서. */
  failureFieldDraftIssueStepIds(): string[];
  /** 초안을 두거나(`null`이면) 지운다. `touched === false`면 건드리지 않은 초안으로 둔다. */
  setBodyDraft(stepId: string, index: number, line: BodyLine | null, touched?: boolean): void;
  /** 그 초안을 건드렸는가(초안이 없으면 false). */
  isBodyDraftTouched(stepId: string, index: number): boolean;
  /** 건드린 초안 가운데 문제가 있는 것의 수 — 0보다 크면 저장·실행을 막는다. */
  bodyDraftIssues(): number;
  /** 고칠 곳이 있는 건드린 초안을 가진 스텝 id — 겹침 없이 처음 나온 순서(안내 문구용). */
  bodyDraftIssueStepIds(): string[];
  setStepExtract(stepId: string, extract: ReadonlyArray<Extract>): void;
  /** Append one extract to an http step (response-based extract authoring).
   *  Commits any pending Monaco buffer first; no-ops if the buffer is unparseable
   *  or the target step is missing / non-http (R7). */
  addStepExtract(stepId: string, extract: Extract): void;

  /** 준비된(재발급 완료) 템플릿 fragment를 선택 스텝의 최상위 조상 뒤(없으면 끝)에
   *  삽입. add* 계열처럼 첫 삽입 스텝 id를 반환 — 호출부가 select(id)로 자동 선택. */
  insertTemplateSteps(prepared: { preparedYaml: string; firstId: string }): string;

  // UI state
  select(id: string | null): void;

  // Monaco-driven (debounced) sync
  setPendingYamlText(text: string): void;
  commitPendingYaml(): void;
  clearPendingYaml(): void;

  /** testRunEpoch를 +1 — 실제 write(recordVerified)는 trustPrefs.ts(localStorage)가
   *  담당, store는 반응성 신호만 소유(D는 등급에 안 섞인다 — trust.ts는 이 액션을 모른다). */
  bumpTestRunEpoch(): void;
}

const INITIAL: Pick<
  ScenarioEditorState,
  | "doc"
  | "model"
  | "yamlText"
  | "yamlError"
  | "selectedStepId"
  | "pendingYamlText"
  | "renameEpoch"
  | "testRunEpoch"
  | "bodyDrafts"
  | "failureFieldDrafts"
  | "untouchedBodyDrafts"
> = {
  doc: null,
  model: null,
  yamlText: "",
  yamlError: null,
  selectedStepId: null,
  pendingYamlText: null,
  renameEpoch: 0,
  testRunEpoch: 0,
  bodyDrafts: {},
  failureFieldDrafts: {},
  untouchedBodyDrafts: {},
};

export const useScenarioEditor = create<ScenarioEditorState>((set, get) => ({
  ...INITIAL,

  loadFromString(yaml) {
    const result = parseScenarioDoc(yaml);
    if ("error" in result) {
      set({
        doc: null,
        model: null,
        yamlText: yaml,
        yamlError: result.error,
        selectedStepId: null,
        pendingYamlText: null,
        bodyDrafts: {},
        failureFieldDrafts: {},
        untouchedBodyDrafts: {},
      });
      return;
    }
    set({
      doc: result.doc,
      model: result.model,
      yamlText: serializeDoc(result.doc),
      yamlError: null,
      selectedStepId: null,
      pendingYamlText: null,
      bodyDrafts: {},
      failureFieldDrafts: {},
      untouchedBodyDrafts: {},
    });
  },

  resetEmpty() {
    get().loadFromString(STARTER_YAML);
  },

  setName(value) {
    dispatch(set, get, { type: "setName", value });
  },
  setCookieJar(value) {
    dispatch(set, get, { type: "setCookieJar", value });
  },
  setDefaultThinkTime(value) {
    dispatch(set, get, { type: "setDefaultThinkTime", value });
  },
  setNotes(value) {
    dispatch(set, get, { type: "setNotes", value });
  },
  setStepsThinkTime(stepIds, value) {
    const model = get().model;
    if (!model) return; // 빈 교집합과 같은 결과(no-op)
    // http leaf 필터(필수 가드): findStepPath는 타입을 가리지 않으므로 컨테이너 id가
    // 섞이면 컨테이너 노드에 think_time을 써서 .strict() Zod가 거부하고,
    // dispatch는 doc을 이미 변형한 뒤라 doc-mutated/model-stale divergence가 남는다.
    const allowed = new Set(flattenHttpSteps(allSteps(model)).map((s) => s.id));
    const filtered = stepIds.filter((id) => allowed.has(id));
    if (filtered.length === 0) return;
    dispatch(set, get, { type: "setStepsThinkTime", stepIds: filtered, value });
  },
  setVariable(key, value) {
    dispatch(set, get, { type: "setVariable", key, value });
  },
  setVariableGen(key, spec) {
    dispatch(set, get, { type: "setVariableGen", key, spec });
  },
  removeVariable(key) {
    dispatch(set, get, { type: "removeVariable", key });
  },
  renameVariable(oldName, newName) {
    const doc = get().doc;
    const model = get().model;
    if (!doc || !model) return "invalid";
    if (get().yamlError !== null) return "invalid"; // 편집 게이트(R7) — 깨진 버퍼 중 무변이
    if (newName === oldName) return "self";
    if (!/^[^\s{}:]+$/.test(newName)) return "invalid";
    if (parallelExtractNames(model).has(oldName)) return "shadow"; // 슬라이스 B
    const collisions = new Set<string>([
      ...collectProducedVars(model),
      ...collectNamespacedProducers(model),
      ...buildVarRefIndex(model).keys(),
    ]);
    if (collisions.has(newName)) return "collision";
    // 트랜잭셔널(reparentStep 선례): clone → apply → reparse → 성공 시에만 커밋.
    const clone = doc.clone();
    applyEdit(clone, { type: "renameVariable", oldName, newName });
    const reparsed = parseScenarioDoc(serializeDoc(clone));
    if ("error" in reparsed) return "invalid"; // 합법성 게이트 — 원본 doc 무오염
    set({
      doc: reparsed.doc,
      model: reparsed.model,
      yamlText: serializeDoc(reparsed.doc),
      yamlError: null,
      renameEpoch: get().renameEpoch + 1,
    });
    return null;
  },
  renameParallelVar(branchName, oldName, newName) {
    const doc = get().doc;
    const model = get().model;
    if (!doc || !model) return "invalid";
    if (get().yamlError !== null) return "invalid"; // 편집 게이트(R6)
    if (newName === oldName) return "self";
    if (!/^[^\s{}:]+$/.test(newName)) return "invalid";
    const flat = flatProducerNames(model);
    if (flat.has(oldName)) return "shadow"; // 방어적 — 패널이 shadow 행 pencil 미표시
    if (flat.has(newName)) return "collision"; // into-shadow
    const display2 = `${branchName}.${newName}`;
    if (collectNamespacedProducers(model).has(display2) || buildVarRefIndex(model).has(display2))
      return "collision"; // namespaced target already produced/referenced
    if ((collectBranchInternalRefs(model).get(display2) ?? []).length > 0) return "collision"; // 분기-내부 dangling bare
    // 트랜잭셔널(reparentStep/renameVariable 선례): clone → apply → reparse → 성공 시에만 커밋.
    const clone = doc.clone();
    applyEdit(clone, { type: "renameParallelVar", branchName, oldName, newName });
    const reparsed = parseScenarioDoc(serializeDoc(clone));
    if ("error" in reparsed) return "invalid"; // 원본 doc 무오염
    set({
      doc: reparsed.doc,
      model: reparsed.model,
      yamlText: serializeDoc(reparsed.doc),
      yamlError: null,
      renameEpoch: get().renameEpoch + 1,
    });
    return null;
  },
  addStep(name) {
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    dispatch(set, get, { type: "addStep", id, name });
    return id;
  },
  addSetupStep(name) {
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    dispatch(set, get, { type: "addSetupStep", id, name });
    return id;
  },
  addLoopStep(name) {
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    const childId = newStepId();
    dispatch(set, get, { type: "addLoopStep", id, name, childId });
    return id;
  },
  addStepInLoop(loopId, name) {
    if (lockedByMix(get(), loopId)) return null;
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    dispatch(set, get, { type: "addStepInLoop", loopId, id, name });
    return id;
  },
  setLoopRepeat(loopId, repeat) {
    dispatch(set, get, { type: "setLoopRepeat", loopId, repeat });
  },
  setLoopWhile(loopId, cond) {
    dispatch(set, get, { type: "setLoopWhile", loopId, cond });
  },
  setLoopKeepThink(loopId, keep) {
    dispatch(set, get, { type: "setLoopKeepThink", loopId, keep });
  },
  addIfStep(name) {
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    const childId = newStepId();
    dispatch(set, get, { type: "addIfStep", id, name, childId });
    return id;
  },
  setIfCond(ifId, cond) {
    dispatch(set, get, { type: "setIfCond", ifId, cond });
  },
  setElifCond(ifId, index, cond) {
    dispatch(set, get, { type: "setElifCond", ifId, index, cond });
  },
  addStepInBranch(ifId, branch, name) {
    if (lockedByMix(get(), ifId)) return null;
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    dispatch(set, get, { type: "addStepInBranch", ifId, branch, id, name });
    return id;
  },
  addLoopInBranch(ifId, branch, name) {
    if (lockedByMix(get(), ifId)) return null;
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    const childId = newStepId();
    dispatch(set, get, { type: "addLoopInBranch", ifId, branch, id, name, childId });
    return id;
  },
  addIfInLoop(loopId, name) {
    if (lockedByMix(get(), loopId)) return null;
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    const childId = newStepId();
    dispatch(set, get, { type: "addIfInLoop", loopId, id, name, childId });
    return id;
  },
  addElif(ifId) {
    if (lockedByMix(get(), ifId)) return;
    const childId = newStepId();
    dispatch(set, get, { type: "addElif", ifId, childId });
  },
  removeElif(ifId, index) {
    if (lockedByMix(get(), ifId)) return;
    dispatch(set, get, { type: "removeElif", ifId, index });
  },
  addParallelStep(name) {
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    const branch1Id = newStepId();
    const branch2Id = newStepId();
    dispatch(set, get, { type: "addParallelStep", id, name, branch1Id, branch2Id });
    return id;
  },
  addBranch(parallelId) {
    if (lockedByMix(get(), parallelId)) return;
    // Generate a non-colliding default name branch{N}
    const model = get().model;
    const found = model ? findStepById(model.steps, parallelId) : null;
    const existingNames = new Set(
      found && isParallelStep(found) ? found.branches.map((b) => b.name) : [],
    );
    let n = existingNames.size + 1;
    while (existingNames.has(`branch${n}`)) n++;
    const name = `branch${n}`;
    const childId = newStepId();
    dispatch(set, get, { type: "addBranch", parallelId, name, childId });
  },
  removeBranch(parallelId, index) {
    if (lockedByMix(get(), parallelId)) return;
    dispatch(set, get, { type: "removeBranch", parallelId, index });
  },
  addStepInParallelBranch(parallelId, branchIndex, name) {
    if (lockedByMix(get(), parallelId)) return null;
    if (get().yamlError !== null) return null; // 편집 게이트(R1) — phantom-select 방지
    const id = newStepId();
    dispatch(set, get, { type: "addStepInParallelBranch", parallelId, branchIndex, id, name });
    return id;
  },
  setBranchName(parallelId, branchIndex, name) {
    dispatch(set, get, { type: "setBranchName", parallelId, branchIndex, name });
  },
  removeStep(stepId) {
    if (lockedByMix(get(), stepId)) return;
    if (get().yamlError !== null) return; // 편집 게이트(R1) — selection clear 이전
    if (get().selectedStepId === stepId) set({ selectedStepId: null });
    dispatch(set, get, { type: "removeStep", stepId });
  },
  moveStep(stepId, toIndex) {
    if (lockedByMix(get(), stepId)) return;
    dispatch(set, get, { type: "moveStep", stepId, toIndex });
  },
  reparentStep(stepId, target) {
    const moved = target.parentId === null ? [stepId] : [stepId, target.parentId];
    if (lockedByMix(get(), ...moved)) return;
    const doc = get().doc;
    if (!doc) return;
    if (get().yamlError !== null) return; // 편집 게이트(R1)
    // 트랜잭셔널(spec R6): clone에 적용 → 재파싱 성공 시에만 커밋. generic dispatch는
    // in-place 변이 후 재파싱 실패 시 롤백이 없다(아래 dispatch 참조) — re-parent는
    // 불법 상태를 만들 수 있는 첫 edit라 원본 doc을 직접 변이하지 않는다.
    const clone = doc.clone();
    applyEdit(clone, { type: "reparentStep", stepId, ...target });
    const reparsed = parseScenarioDoc(serializeDoc(clone));
    if ("error" in reparsed) return; // 합법성 게이트(R2) 뚫린 버그 가드 — 상태 무변이 no-op
    set({
      doc: reparsed.doc,
      model: reparsed.model,
      yamlText: serializeDoc(reparsed.doc),
      yamlError: null,
      ...pruneFailureFieldDrafts(get(), reparsed.model, false),
    });
  },
  moveStepToSection(stepId, to) {
    const { doc, model } = get();
    if (!doc || !model) return;
    if (get().yamlError !== null) return;
    const ok =
      to === "setup"
        ? model.steps.some((s) => s.id === stepId && s.type === "http")
        : isSetupStep(model, stepId);
    if (!ok) return;
    const clone = doc.clone();
    applyEdit(clone, { type: "moveStepSection", stepId, to });
    const reparsed = parseScenarioDoc(serializeDoc(clone));
    if ("error" in reparsed) return;
    set({
      doc: reparsed.doc,
      model: reparsed.model,
      yamlText: serializeDoc(reparsed.doc),
      yamlError: null,
      ...pruneFailureFieldDrafts(get(), reparsed.model, false),
    });
  },
  setStepField(stepId, path, value) {
    dispatch(set, get, { type: "setStepField", stepId, path, value });
  },
  setStepStatusLines(stepId, lines) {
    dispatch(set, get, { type: "setStepStatusLines", stepId, lines });
  },
  setStepFailureFields(stepId, fields) {
    dispatch(set, get, { type: "setStepFailureFields", stepId, fields });
  },
  editFailureFields(stepId, next) {
    if (get().yamlError !== null) return;
    const verdict = resolveDraft(next);
    const hadFields = () => {
      const m = get().model;
      const step = m ? findStepById(allSteps(m), stepId) : null;
      return step?.type === "http" && step.failure_fields !== undefined;
    };
    if (verdict.kind === "write") {
      get().setStepFailureFields(stepId, verdict.fields);
      set({ failureFieldDrafts: withoutKey(get().failureFieldDrafts, stepId) });
      return;
    }
    if (verdict.kind === "clear") {
      if (hadFields()) get().setStepFailureFields(stepId, null);
      set({ failureFieldDrafts: withoutKey(get().failureFieldDrafts, stepId) });
      return;
    }
    if (verdict.kind === "code_empty" && hadFields()) get().setStepFailureFields(stepId, null);
    set({ failureFieldDrafts: { ...get().failureFieldDrafts, [stepId]: next } });
  },
  clearFailureFields(stepId) {
    if (get().yamlError !== null) return;
    const m = get().model;
    const step = m ? findStepById(allSteps(m), stepId) : null;
    if (step?.type === "http" && step.failure_fields !== undefined) {
      get().setStepFailureFields(stepId, null);
    }
    set({ failureFieldDrafts: withoutKey(get().failureFieldDrafts, stepId) });
  },
  failureFieldDraftIssueStepIds() {
    return Object.entries(get().failureFieldDrafts)
      .filter(([, d]) => resolveDraft(d).kind === "invalid")
      .map(([id]) => id);
  },
  setStepBodyCheck(stepId, index, line) {
    const before = get().model;
    dispatch(set, get, { type: "setStepBodyCheck", stepId, index, line });
    if (line !== null || get().model === before) return; // 쓰기거나 바뀐 것이 없으면 초안 그대로
    const prefix = `${stepId}:`;
    const keep = <T>(m: Record<string, T>): Record<string, T> =>
      Object.fromEntries(Object.entries(m).filter(([k]) => !k.startsWith(prefix)));
    set({
      bodyDrafts: keep(get().bodyDrafts),
      untouchedBodyDrafts: keep(get().untouchedBodyDrafts),
    });
  },
  setBodyDraft(stepId, index, line, touched = true) {
    const key = draftKey(stepId, index);
    const next = { ...get().bodyDrafts };
    const untouched = { ...get().untouchedBodyDrafts };
    if (line === null) delete next[key];
    else next[key] = line;
    if (line === null || touched) delete untouched[key];
    else untouched[key] = true;
    set({ bodyDrafts: next, untouchedBodyDrafts: untouched });
  },
  isBodyDraftTouched(stepId, index) {
    const key = draftKey(stepId, index);
    return key in get().bodyDrafts && !(key in get().untouchedBodyDrafts);
  },
  bodyDraftIssues() {
    return draftIssueKeys(get()).length;
  },
  bodyDraftIssueStepIds() {
    const ids: string[] = [];
    for (const k of draftIssueKeys(get())) {
      const id = k.slice(0, k.lastIndexOf(":"));
      if (!ids.includes(id)) ids.push(id);
    }
    return ids;
  },
  setStepExtract(stepId, extract) {
    dispatch(set, get, { type: "setStepExtract", stepId, extract });
  },
  addStepExtract(stepId, extract) {
    // (a) Commit any uncommitted Monaco buffer first — the test-run panel is reachable
    // below the YAML tab during the debounce window, so doc/model can be stale.
    if (get().pendingYamlText !== null) {
      get().commitPendingYaml();
      // Unparseable buffer: commitPendingYaml set yamlError and left doc/model stale.
      // Writing now would clobber the user's uncommitted edits — no-op instead.
      if (get().yamlError !== null) return;
    }
    const model = get().model;
    if (!model) return;
    const step = findStepById(allSteps(model), stepId);
    if (!step || step.type !== "http") return; // deleted or non-http target → no-op (R7)
    dispatch(set, get, {
      type: "setStepExtract",
      stepId,
      extract: [...step.extract, extract],
    });
  },
  insertTemplateSteps(prepared) {
    const afterTopIndex = topAncestorIndex(get().model?.steps ?? [], get().selectedStepId);
    dispatch(set, get, {
      type: "insertSteps",
      afterTopIndex,
      stepsYaml: prepared.preparedYaml,
    });
    return prepared.firstId;
  },

  select(id) {
    set({ selectedStepId: id });
  },

  // setPendingYamlText ONLY stores the text — it MUST NOT re-derive model.
  // Tests rely on referential equality: s.model === initialModel after this call.
  setPendingYamlText(text) {
    set({ pendingYamlText: text });
  },
  commitPendingYaml() {
    const text = get().pendingYamlText;
    if (text === null) return;
    const result = parseScenarioDoc(text);
    if ("error" in result) {
      // MUST NOT replace model — tests assert referential equality is preserved.
      set({ yamlError: result.error });
      return;
    }
    set({
      doc: result.doc,
      model: result.model,
      yamlText: serializeDoc(result.doc),
      yamlError: null,
      pendingYamlText: null,
      ...pruneBodyDrafts(get(), result.model, true),
      ...pruneFailureFieldDrafts(get(), result.model, true),
    });
  },
  clearPendingYaml() {
    set({ pendingYamlText: null, yamlError: null });
  },

  bumpTestRunEpoch: () => set({ testRunEpoch: get().testRunEpoch + 1 }),
}));

function dispatch(
  set: StoreApi<ScenarioEditorState>["setState"],
  get: () => ScenarioEditorState,
  edit: Edit,
): void {
  const doc = get().doc;
  if (!doc) return;
  if (get().yamlError !== null) return; // 편집 게이트(R1): 깨진 YAML 버퍼 동안 무변이
  applyEdit(doc, edit);
  // Re-derive model from the mutated doc. This guarantees the model in state
  // is always the Zod-validated canonical output, not a raw mutation.
  const reparsed = parseScenarioDoc(serializeDoc(doc));
  if ("error" in reparsed) {
    set({ yamlError: reparsed.error });
    return;
  }
  set({
    doc: reparsed.doc,
    model: reparsed.model,
    yamlText: serializeDoc(reparsed.doc),
    yamlError: null,
    ...pruneBodyDrafts(get(), reparsed.model, false),
    ...pruneFailureFieldDrafts(get(), reparsed.model, false),
  });
}

/** 흐름 나누기와 그 안의 스텝은 모양(옮기기·지우기·더하기)을 YAML에서만 바꾼다. */
function lockedByMix(state: Pick<ScenarioEditorState, "model">, ...ids: string[]): boolean {
  const { model } = state;
  return model !== null && ids.some((id) => isInMix(model.steps, id));
}

function draftKey(stepId: string, index: number): string {
  return `${stepId}:${index}`;
}

/** 고칠 곳이 있는 건드린 초안의 키 — 줄 규칙과 시나리오 전체 정규식 줄 상한(`bodyDraftIssue`).
 *  정규식 초안은 문제가 없어 보여도 센다: 상한으로 막혔다가 다른 곳 편집으로 상한 아래가 된 줄은
 *  아직 YAML에 없고(그 스텝의 에디터가 열리면 쓴다 — `BodyCheckEditor`), 그대로 저장하면 사라진다.
 *  키는 `${stepId}:${index}`. */
function draftIssueKeys(
  state: Pick<ScenarioEditorState, "bodyDrafts" | "untouchedBodyDrafts" | "model">,
): string[] {
  const untouched = state.untouchedBodyDrafts;
  const http = state.model ? flattenHttpSteps(allSteps(state.model)) : [];
  return Object.entries(state.bodyDrafts)
    .filter(([k, d]) => {
      if (k in untouched) return false;
      const at = k.lastIndexOf(":");
      const issue = bodyDraftIssue(http, k.slice(0, at), Number(k.slice(at + 1)), d);
      return issue !== null || opValueKind(d.op) === "regex";
    })
    .map(([k]) => k);
}

/** 초안 버리기: 스텝이 없어진 초안은 늘, `linesChanged`면 그 스텝 본문 줄이 바뀐 초안도.
 *  키는 `${stepId}:${index}` — ULID에는 `:`가 없어 마지막 `:` 앞이 스텝 id다. */
function pruneBodyDrafts(
  state: Pick<ScenarioEditorState, "bodyDrafts" | "untouchedBodyDrafts" | "model">,
  next: Scenario,
  linesChanged: boolean,
): Pick<ScenarioEditorState, "bodyDrafts" | "untouchedBodyDrafts"> {
  const drafts = state.bodyDrafts;
  const prev = state.model;
  const keys = Object.keys(drafts);
  if (keys.length === 0)
    return { bodyDrafts: drafts, untouchedBodyDrafts: state.untouchedBodyDrafts };
  const linesOf = (m: Scenario | null, id: string): string | null => {
    const s = m ? findStepById(allSteps(m), id) : null;
    return s && s.type === "http" ? JSON.stringify(bodyLines(s.assert)) : null;
  };
  const out: Record<string, BodyLine> = {};
  let dropped = false;
  for (const key of keys) {
    const id = key.slice(0, key.lastIndexOf(":"));
    const now = linesOf(next, id);
    const keep = now !== null && (!linesChanged || linesOf(prev, id) === now);
    if (keep) out[key] = drafts[key];
    else dropped = true;
  }
  if (!dropped) return { bodyDrafts: drafts, untouchedBodyDrafts: state.untouchedBodyDrafts };
  const untouched = Object.fromEntries(
    Object.keys(state.untouchedBodyDrafts)
      .filter((k) => k in out)
      .map((k) => [k, true as const]),
  );
  return { bodyDrafts: out, untouchedBodyDrafts: untouched };
}

function withoutKey<T>(m: Record<string, T>, key: string): Record<string, T> {
  if (!(key in m)) return m;
  const rest = { ...m };
  delete rest[key];
  return rest;
}

/** 실패 응답 칸 초안 버리기: 그 스텝이 http로 없어졌거나, 준비 스텝이 됐거나(묶음이 그려지지 않아 고칠 길이
 *  없다), `changed`이면서 그 스텝의 `failure_fields`가 바뀌었을 때. 바뀐 것이 없으면 같은 객체. */
function pruneFailureFieldDrafts(
  state: Pick<ScenarioEditorState, "failureFieldDrafts" | "model">,
  next: Scenario,
  changed: boolean,
): Pick<ScenarioEditorState, "failureFieldDrafts"> {
  const drafts = state.failureFieldDrafts;
  const ids = Object.keys(drafts);
  if (ids.length === 0) return { failureFieldDrafts: drafts };
  const fieldsOf = (m: Scenario | null, id: string): string | null => {
    const s = m ? findStepById(allSteps(m), id) : null;
    return s && s.type === "http" ? JSON.stringify(s.failure_fields ?? null) : null;
  };
  const out: Record<string, FailureFieldsDraft> = {};
  let dropped = false;
  for (const id of ids) {
    const now = fieldsOf(next, id);
    const keep =
      now !== null && !isSetupStep(next, id) && (!changed || fieldsOf(state.model, id) === now);
    if (keep) out[id] = drafts[id];
    else dropped = true;
  }
  return { failureFieldDrafts: dropped ? out : drafts };
}

// Zustand v5 does not expose getInitialState() out of the box.
// This shim is used by tests to reset store state between test runs:
//   useScenarioEditor.setState(useScenarioEditor.getInitialState())
// It copies the plain data fields from INITIAL and keeps action references
// from the live store (spreading is safe because Zustand stores plain objects,
// not class instances).
// Action references in Zustand v5 are stable (closed over set/get at store
// creation time), so we capture them once at module load instead of calling
// getState() once per action per getInitialState() call.
const actions = (() => {
  const s = useScenarioEditor.getState();
  return {
    loadFromString: s.loadFromString,
    resetEmpty: s.resetEmpty,
    setName: s.setName,
    setCookieJar: s.setCookieJar,
    setDefaultThinkTime: s.setDefaultThinkTime,
    setNotes: s.setNotes,
    setStepsThinkTime: s.setStepsThinkTime,
    setVariable: s.setVariable,
    setVariableGen: s.setVariableGen,
    removeVariable: s.removeVariable,
    renameVariable: s.renameVariable,
    renameParallelVar: s.renameParallelVar,
    addStep: s.addStep,
    addSetupStep: s.addSetupStep,
    addLoopStep: s.addLoopStep,
    addStepInLoop: s.addStepInLoop,
    setLoopRepeat: s.setLoopRepeat,
    setLoopWhile: s.setLoopWhile,
    setLoopKeepThink: s.setLoopKeepThink,
    addIfStep: s.addIfStep,
    setIfCond: s.setIfCond,
    setElifCond: s.setElifCond,
    addStepInBranch: s.addStepInBranch,
    addLoopInBranch: s.addLoopInBranch,
    addIfInLoop: s.addIfInLoop,
    addElif: s.addElif,
    removeElif: s.removeElif,
    addParallelStep: s.addParallelStep,
    addBranch: s.addBranch,
    removeBranch: s.removeBranch,
    addStepInParallelBranch: s.addStepInParallelBranch,
    setBranchName: s.setBranchName,
    removeStep: s.removeStep,
    moveStep: s.moveStep,
    reparentStep: s.reparentStep,
    moveStepToSection: s.moveStepToSection,
    setStepField: s.setStepField,
    setStepStatusLines: s.setStepStatusLines,
    setStepBodyCheck: s.setStepBodyCheck,
    setStepFailureFields: s.setStepFailureFields,
    editFailureFields: s.editFailureFields,
    clearFailureFields: s.clearFailureFields,
    failureFieldDraftIssueStepIds: s.failureFieldDraftIssueStepIds,
    setBodyDraft: s.setBodyDraft,
    isBodyDraftTouched: s.isBodyDraftTouched,
    bodyDraftIssues: s.bodyDraftIssues,
    bodyDraftIssueStepIds: s.bodyDraftIssueStepIds,
    setStepExtract: s.setStepExtract,
    addStepExtract: s.addStepExtract,
    insertTemplateSteps: s.insertTemplateSteps,
    select: s.select,
    setPendingYamlText: s.setPendingYamlText,
    commitPendingYaml: s.commitPendingYaml,
    clearPendingYaml: s.clearPendingYaml,
    bumpTestRunEpoch: s.bumpTestRunEpoch,
  };
})();

(useScenarioEditor as unknown as { getInitialState: () => ScenarioEditorState }).getInitialState =
  () => ({ ...INITIAL, ...actions });
