import type {
  DevNoteRecord,
  GhIssueRecord,
  GhPrRecord,
  ProjectCardView,
  ProjectWorkspaceDetail,
} from "../types";
import { ProjectLibrary } from "./ProjectLibrary";
import { ProjectWorkspace } from "./ProjectWorkspace";

interface Props {
  projects: ProjectCardView[];
  ownerLogin: string | null;
  selectedWorkspace: ProjectWorkspaceDetail | null;
  loadingWorkspace: boolean;
  privacyMasked: boolean;
  onSelectProject: (projectId: string) => void;
  onBackToList: () => void;
  onScanRoot: (rootPath: string) => Promise<void>;
  onOpenProjectEditor: (card?: ProjectCardView) => void;
  onRefreshProject: (projectId: string) => Promise<void>;
  onSyncProjectGithub: (projectId: string) => Promise<void>;
  onOpenSession: (sessionId: string) => void;
  onOpenCreateIssue: (projectId: string) => void;
  onOpenCreatePr: (projectId: string) => void;
  onOpenIssueDetail: (issue: GhIssueRecord) => void;
  onOpenPrDetail: (pr: GhPrRecord) => void;
  onOpenNoteEditor: (projectId: string, note?: DevNoteRecord) => void;
  onOpenChronicle: (projectId: string) => void;
  onMergeProjects: (projectIds: string[]) => Promise<void>;
  onToast: (msg: string, isError?: boolean) => void;
}

export function ProjectsView({
  projects,
  ownerLogin,
  selectedWorkspace,
  loadingWorkspace,
  privacyMasked,
  onSelectProject,
  onBackToList,
  onScanRoot,
  onOpenProjectEditor,
  onRefreshProject,
  onSyncProjectGithub,
  onOpenSession,
  onOpenCreateIssue,
  onOpenCreatePr,
  onOpenIssueDetail,
  onOpenPrDetail,
  onOpenNoteEditor,
  onOpenChronicle,
  onMergeProjects,
  onToast,
}: Props) {
  if (selectedWorkspace) {
    return (
      <ProjectWorkspace
        // 换项目时重置页签、展开状态等本地状态
        key={selectedWorkspace.card.project.id}
        workspace={selectedWorkspace}
        loading={loadingWorkspace}
        privacyMasked={privacyMasked}
        onBack={onBackToList}
        onRefreshProject={onRefreshProject}
        onSyncProjectGithub={onSyncProjectGithub}
        onOpenProjectEditor={onOpenProjectEditor}
        onOpenSession={onOpenSession}
        onOpenCreateIssue={onOpenCreateIssue}
        onOpenCreatePr={onOpenCreatePr}
        onOpenIssueDetail={onOpenIssueDetail}
        onOpenPrDetail={onOpenPrDetail}
        onOpenNoteEditor={onOpenNoteEditor}
        onOpenChronicle={onOpenChronicle}
        onToast={onToast}
      />
    );
  }

  return (
    <ProjectLibrary
      projects={projects}
      ownerLogin={ownerLogin}
      privacyMasked={privacyMasked}
      onSelectProject={onSelectProject}
      onScanRoot={onScanRoot}
      onOpenProjectEditor={onOpenProjectEditor}
      onMergeProjects={onMergeProjects}
    />
  );
}
