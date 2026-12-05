import type { Widen } from "@/locale/localized-catalog";
import type { sweeperRootsMessagesEn } from "@/sweeper/sweeper-roots-messages";

export const sweeperRootsMessagesKo: Widen<typeof sweeperRootsMessagesEn> = {
  title: "내 프로젝트 폴더 정리",
  help: "ARC는 등록된 각 폴더 아래의 Git 저장소를 24시간마다 스캔하고, gitignore에 포함된 알려진 생성 경로만 삭제합니다.",
  empty:
    "등록된 프로젝트 폴더가 없습니다. 내 프로젝트 폴더 정리가 꺼져 있습니다.",
  on: "내 프로젝트 폴더 정리가 켜져 있습니다.",
  off: "내 프로젝트 폴더 정리가 꺼져 있습니다.",
  checking: "등록된 폴더를 확인하는 중…",
  pathLabel: "폴더 경로",
  add: "폴더 추가",
  pause: "일시 중지",
  resume: "재개",
  remove: "제거",
  active: "활성",
  paused: "일시 중지됨",
  rootLine: "{state} · 마지막 스캔 {last} · 다음 스캔 {next}",
  notYet: "아직 없음",
  figureCandidates: "정리 후보 {count}개",
  figureProtected: "보호됨 {count}개",
  figureProtectedWithReason: "보호됨 {count}개 ({reason})",
  figureReclaimed: "{size} 회수",
  noticeTitle: "이 폴더를 등록하기 전에",
  noticeHeading: "이 폴더를 등록하기 전에: {path}",
  noticeBuild:
    "30일 동안 사용하지 않은 빌드 산출물 (target/, dist/, build/, .next/ …)",
  noticeDeps:
    "90일 동안 사용하지 않은 의존성 디렉터리 (node_modules/, .venv/ …). 사용하지 않는 의존성 삭제가 켜져 있을 때만 해당",
  noticeDepsLine: "{deps} ({state})",
  depsUnknown: "현재 상태 알 수 없음",
  depsOn: "현재 켜짐",
  depsOff: "현재 꺼짐",
  noticeKeep:
    "추적 중인 파일, .env, 이 목록 밖의 gitignore 파일은 절대 삭제하지 않습니다.",
  noticePermanent:
    "영구 삭제: 삭제된 파일은 휴지통으로 이동하지 않으며 되돌릴 수 없습니다.",
  noticeControl: "폴더는 여기서 언제든지 일시 중지하거나 제거할 수 있습니다.",
  refused:
    "데몬이 변경을 거부했습니다. 폴더가 존재하는지, 이미 등록된 다른 폴더의 안에 있거나 그 폴더를 포함하지 않는지 확인하세요.",
  refusedWithCode:
    "데몬이 변경을 거부했습니다. 폴더가 존재하는지, 이미 등록된 다른 폴더의 안에 있거나 그 폴더를 포함하지 않는지 확인하세요. ({code})",
  uncertain:
    "ARC가 변경을 확인하지 못했습니다. 아래 폴더 목록은 데몬에서 다시 읽은 것입니다. 변경 내용이 보이지 않으면 폴더가 존재하는지, 이미 등록된 다른 폴더의 안에 있거나 그 폴더를 포함하지 않는지 확인하세요.",
  stale: "폴더 목록을 다시 읽지 못해 최신 상태가 아닐 수 있습니다.",
  unavailable: "데몬에 연결할 수 없습니다. 데몬이 실행된 뒤 다시 시도하세요.",
  statusRegistered: "등록함: {subject}",
  statusPaused: "일시 중지함: {subject}",
  statusResumed: "재개함: {subject}",
  statusRemoved: "제거함: {subject}",
  statusNoChange: "변경 없음: {subject}",
  activity: "최근 프로젝트 정리 활동",
  readActivity: "활동 불러오기",
  activityEmpty: "기록된 프로젝트 정리 활동이 없습니다.",
  activityFailed: "프로젝트 정리 활동을 사용할 수 없습니다.",
  classDependency: "의존성 디렉터리",
  classBuild: "빌드 산출물",
  activityReclaimed: "{bytes} 바이트 회수",
  activityEstimated: "{bytes} 바이트 추정",
};
