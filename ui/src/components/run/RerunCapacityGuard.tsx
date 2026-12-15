import type { useCreateRun } from "../../api/hooks";
import { CapacityConflictDialog } from "./CapacityConflictDialog";
import { useCapacityConflict } from "./capacityConflict";
import type { Profile } from "../../api/schemas";

type Props = {
  mutation: ReturnType<typeof useCreateRun>;
  onCreated: (runId: string) => void;
  restoreFocusTo?: () => HTMLElement | null;
};

/** 「동일 설정 즉시 재실행」 두 길이 공유하는 풀 용량 부족 팝업. 열려 있을 때만 풀 목록을 조회한다. */
export function RerunCapacityGuard({ mutation, onCreated, restoreFocusTo }: Props) {
  const { conflict, cancel } = useCapacityConflict(mutation);
  const retry = (profile: Profile, force: boolean) => {
    const vars = mutation.variables;
    if (!vars) return;
    mutation.mutate(
      { ...vars, profile, force: force || undefined },
      { onSuccess: (run) => onCreated(run.id) },
    );
  };
  return (
    <CapacityConflictDialog
      conflict={conflict}
      pending={mutation.isPending}
      onReduce={(p) => retry(p, false)}
      onForce={(p) => retry(p, true)}
      onRetry={(p) => retry(p, false)}
      onCancel={cancel}
      restoreFocusTo={restoreFocusTo}
    />
  );
}
