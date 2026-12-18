import { useCallback, useEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useCreateScenario, useScenarios } from "../api/hooks";
import { Breadcrumb } from "../components/Breadcrumb";
import { Button } from "../components/Button";
import { GroupButton } from "../components/scenario-groups/GroupButton";
import { EditorShell } from "../components/scenario/EditorShell";
import { InsertTemplateModal } from "../components/scenario/InsertTemplateModal";
import { SaveTemplateDialog } from "../components/scenario/SaveTemplateDialog";
import { TestRunSection } from "../components/scenario/TestRunSection";
import { UnsavedChangesDialog } from "../components/UnsavedChangesDialog";
import { Callout } from "../components/ui/Callout";
import { useBodyDraftBlocked } from "../scenario/bodyDraftBlocked";
import { useUnsavedGuard } from "../hooks/useUnsavedGuard";
import { ko } from "../i18n/ko";
import { groupNames } from "../scenario/grouping";
import { useScenarioEditor } from "../scenario/store";
import { BLANK_TEMPLATE_YAML, SCENARIO_TEMPLATES } from "../scenario/templates";
import { adoptDraftBucket } from "../scenario/trustPrefs";

// 빈 템플릿이 곧 기존 STARTER — 단일 소스는 templates.ts (기존 import 호환 re-export).
export const STARTER_YAML = BLANK_TEMPLATE_YAML;

export function ScenarioNewPage() {
  const navigate = useNavigate();
  const mutation = useCreateScenario();
  const { data: scenarioList } = useScenarios();
  const [group, setGroup] = useState<string | null>(null);
  const existingGroups = groupNames(scenarioList?.scenarios ?? []);
  // null = 템플릿 선택 단계(EditorShell mount 이전 — initialYaml은 mount 1회 고정이라
  // 선택을 mount 앞에 둔다, spec §4). 선택 후엔 그 YAML이 에디터 시드.
  const [seedYaml, setSeedYaml] = useState<string | null>(null);
  const [yamlText, setYamlText] = useState("");
  const [originalYaml, setOriginalYaml] = useState("");
  const [saveTplOpen, setSaveTplOpen] = useState(false);
  const [insertTplOpen, setInsertTplOpen] = useState(false);
  // 템플릿 진입점 게이트: store 상태로 판단
  const editorModel = useScenarioEditor((s) => s.model);
  const editorYamlError = useScenarioEditor((s) => s.yamlError);
  const tplReady = editorModel !== null && editorYamlError === null;
  // 고칠 곳이 있는 본문 검사 초안(YAML에 안 쓰임) — 만들면 그 줄이 조용히 빠지므로 막는다(US5).
  // 막는 이유 글(스텝 이름 포함), 없으면 null.
  const draftBlocked = useBodyDraftBlocked();

  const handleEditorChange = useCallback((next: string) => {
    setYamlText(next);
  }, []);

  const dirty = yamlText !== originalYaml;
  const { blocker, bypassNext } = useUnsavedGuard(dirty || draftBlocked !== null);

  // dirty baseline은 여기서 선험 확정한다. EditorShell의 첫 onChange는 mount-렌더에
  // 캡처된 *pre-load* store 텍스트(싱글톤 잔존물)라 baseline 시딩에 쓸 수 없다 —
  // 대신 mount 전에 store를 선적재해 "첫 onChange == canonical 템플릿"을 만들고,
  // 그 canonical을 yamlText/originalYaml 양쪽에 시드한다(미수정 = dirty false).
  const chooseTemplate = useCallback((yaml: string) => {
    useScenarioEditor.getState().loadFromString(yaml);
    const canonical = useScenarioEditor.getState().yamlText;
    setSeedYaml(yaml);
    setYamlText(canonical);
    setOriginalYaml(canonical);
  }, []);

  const location = useLocation();
  const importedYaml = (location.state as { importedYaml?: string } | null)?.importedYaml;
  const didImportSeed = useRef(false);
  useEffect(() => {
    if (importedYaml && !didImportSeed.current) {
      didImportSeed.current = true;
      chooseTemplate(importedYaml); // 갤러리 게이트(seedYaml===null)가 editor mount를 store 적재 뒤로 미룸
    }
  }, [importedYaml, chooseTemplate]);

  const cancel = () => navigate("/");

  if (seedYaml === null) {
    return (
      <div className="flex flex-col gap-4">
        <Breadcrumb
          items={[{ label: ko.nav.scenarios, to: "/" }, { label: ko.pages.newScenario }]}
        />
        <div className="flex items-center justify-between">
          <h2 className="text-xl font-semibold">{ko.pages.newScenario}</h2>
          <Button variant="secondary" onClick={() => navigate("/")}>
            {ko.editor.cancel}
          </Button>
        </div>
        <section aria-label={ko.templates.galleryAria} className="flex flex-col gap-2">
          <p className="text-sm font-medium text-slate-700">{ko.templates.galleryTitle}</p>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 max-w-3xl">
            {SCENARIO_TEMPLATES.map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => chooseTemplate(t.yaml)}
                className="rounded-md border border-slate-300 bg-white p-4 text-left hover:border-slate-500 hover:bg-slate-50"
              >
                <span className="block font-medium text-slate-900">{t.name}</span>
                <span className="mt-1 block text-xs text-slate-500">{t.description}</span>
              </button>
            ))}
          </div>
          <p className="text-xs text-slate-400">{ko.templates.galleryHint}</p>
        </section>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-4">
      <Breadcrumb items={[{ label: ko.nav.scenarios, to: "/" }, { label: ko.pages.newScenario }]} />
      <div className="flex items-center justify-between">
        <div className="flex min-w-0 items-center gap-2">
          <h2 className="text-xl font-semibold">{ko.pages.newScenario}</h2>
          <GroupButton
            group={group}
            names={existingGroups}
            onPick={(g) => {
              setGroup(g);
              return true;
            }}
          />
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            onClick={() => setSaveTplOpen(true)}
            disabled={!tplReady}
            title={tplReady ? undefined : ko.stepTemplates.gateTooltip}
          >
            {ko.stepTemplates.saveButton}
          </Button>
          <Button
            variant="secondary"
            onClick={() => setInsertTplOpen(true)}
            disabled={!tplReady}
            title={tplReady ? undefined : ko.stepTemplates.gateTooltip}
          >
            {ko.stepTemplates.insertButton}
          </Button>
          {draftBlocked !== null && (
            <span className="text-xs text-amber-700">{draftBlocked}</span>
          )}
          <Button
            onClick={() =>
              mutation.mutate(
                { yaml: yamlText, group },
                {
                  onSuccess: (created) => {
                    adoptDraftBucket(created.id); // ← navigate 이전
                    bypassNext();
                    navigate(`/scenarios/${created.id}`);
                  },
                },
              )
            }
            disabled={mutation.isPending || yamlText.trim().length === 0 || draftBlocked !== null}
          >
            {mutation.isPending ? ko.editor.creating : ko.editor.create}
          </Button>
          <Button variant="secondary" onClick={cancel}>
            {ko.editor.cancel}
          </Button>
        </div>
      </div>

      {mutation.error && <Callout variant="error">{(mutation.error as Error).message}</Callout>}

      <EditorShell initialYaml={seedYaml} onChange={handleEditorChange} />

      <TestRunSection yamlText={yamlText} />

      {saveTplOpen && <SaveTemplateDialog onClose={() => setSaveTplOpen(false)} />}
      {insertTplOpen && <InsertTemplateModal onClose={() => setInsertTplOpen(false)} />}
      <UnsavedChangesDialog
        open={blocker.state === "blocked"}
        body={ko.editor.discardConfirm}
        onStay={() => blocker.reset?.()}
        onDiscard={() => blocker.proceed?.()}
      />
    </div>
  );
}
