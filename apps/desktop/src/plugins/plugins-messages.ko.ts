import type { Widen } from "@/locale/localized-catalog";
import type {
  capabilityLabelsEn,
  enforcementLabelsEn,
  modeLabelsEn,
  pluginsMessagesEn,
  scopeLabelsEn,
  statusLabelsEn,
  unavailableLabelsEn,
} from "@/plugins/plugins-messages";

export const pluginsMessagesKo: Widen<typeof pluginsMessagesEn> = {
  title: "플러그인",
  help: "새로고침은 설치 위치만 읽으며 벤더 설정을 바꾸지 않습니다. 벤더 스위치는 ARC의 처리만 일시 중지하며 훅은 설치된 채로 남습니다.",
  refresh: "벤더 새로고침",
  checking: "벤더 확인 중…",
  lastChecked: "마지막 확인",
  neverChecked: "아직 확인하지 않았습니다.",
  unsupported: "이 데몬에서는 사용할 수 없음",
  failed: "벤더 카탈로그를 사용할 수 없음",
  stale: "마지막으로 확인한 카탈로그를 표시 중",
  discovered: "발견됨 ({count})",
  notDiscovered: "발견되지 않음 ({count})",
  none: "없음",
  coverage: "적용 범위",
  install: "설치",
  noLocation: "확인한 문서화된 위치 없음",
  notInstalled: "{scope}: 설치되지 않음",
  installed: "{scope}: 설치됨 · 버전 {version} · {location}",
  detectionUnavailable: "{scope}: 감지할 수 없음 · {reason}",
  unavailable: "사용할 수 없음 · {reason}",
  notObserved: "사용할 수 없음 · ARC가 관측하지 않음",
  yes: "예",
  no: "아니요",
  enabled: "사용함",
  connected: "연결됨",
  localHook: "로컬 훅 지원",
  marketplace: "마켓플레이스 링크",
  marketplaceSource: "{url} · 출처 {source}",
  adapterVersion: "어댑터 버전",
  policyCoverage: "정책 적용 범위",
  testedVersions: "테스트한 호스트 버전",
  testedRange: "{minimum} ~ {maximum}",
  capabilities: "기능",
  eventPaths: "이벤트 경로",
  vendorStatus: "{mode} · {reason}",
};

export const modeLabelsKo: Widen<typeof modeLabelsEn> = {
  managed: "Managed",
  rewrite: "Rewrite",
  guard: "Guard",
  observe: "Observe",
};

export const scopeLabelsKo: Widen<typeof scopeLabelsEn> = {
  global: "전역",
  user: "사용자",
  project: "프로젝트",
};

export const unavailableLabelsKo: Widen<typeof unavailableLabelsEn> = {
  timeout: "버전 조회 시간 초과",
  unreadable_manifest: "매니페스트를 읽을 수 없음",
  version_query_failed: "버전 조회 실패",
  project_scope_not_requested: "프로젝트 범위를 요청하지 않음",
};

export const capabilityLabelsKo: Widen<typeof capabilityLabelsEn> = {
  "session.open": "세션 시작",
  "session.heartbeat": "세션 하트비트",
  "session.close": "세션 종료",
  "tool.pre": "도구 실행 전",
  "tool.post": "도구 실행 후",
  "command.rewrite": "명령 대체",
  "command.block": "명령 차단",
  "managed.exec": "ARC 런처",
  "process.owner": "프로세스 소유권",
  "browser.owner": "브라우저 소유권",
  "worktree.owner": "워크트리 소유권",
  "conversation.inventory": "대화 목록",
  "conversation.delete": "대화 삭제",
};

export const statusLabelsKo: Widen<typeof statusLabelsEn> = {
  documented: "벤더가 문서화함 · ARC는 구현하지 않음",
  "contract-test": "ARC 테스트 완료 (계약)",
  "runtime-smoke": "ARC 테스트 완료 (런타임 스모크)",
  "integration-pass": "ARC 테스트 완료 (통합)",
  "release-eligible": "릴리스 가능",
};

export const enforcementLabelsKo: Widen<typeof enforcementLabelsEn> = {
  unsupported: "지원되지 않음",
  excluded: "제외됨",
};
