import type {
  meterTrendMessagesEn,
  trendRangeMessagesEn,
} from "@/dashboard/meter-trend-messages";
import type { Widen } from "@/locale/localized-catalog";

export const trendRangeMessagesKo: Widen<typeof trendRangeMessagesEn> = {
  hour: { label: "시간", help: "최근 1시간: 1분 단위 버킷 60개" },
  day: { label: "일", help: "최근 1일: 1시간 단위 버킷 24개" },
  week: { label: "주", help: "최근 1주: 1일 단위 버킷 7개" },
  month: { label: "월", help: "최근 1개월: 1일 단위 버킷 30개" },
};

export const meterTrendMessagesKo: Widen<typeof meterTrendMessagesEn> = {
  heading: "사용량 추이",
  rangeGroup: "추이 범위",
  series: "버킷별 CPU 코어·초(막대). 점선 표시는 데이터가 없는 버킷입니다.",
  rollupHelp:
    "추이에는 최근 샘플과 보존된 집계가 포함됩니다. 버킷은 UTC 기준으로 나뉘고 라벨은 현지 시간으로 표시됩니다.",
  loading: "추이를 읽는 중…",
  unavailable: "추이를 읽을 수 없습니다.",
  summary:
    "{range}: 버킷 {total}개 중 {filled}개에 데이터가 있습니다. 최고 CPU {peak} 코어·초.",
  summaryEmpty: "{range}: 아직 데이터가 있는 버킷이 없습니다.",
  tableCaption: "버킷별 사용량 추이",
  start: "버킷 시작 (현지 시간)",
  cpu: "CPU 코어·초",
  memory: "최대 메모리",
  disk: "디스크 쓰기",
  jobs: "작업",
  noData: "데이터 없음",
  unknown: "알 수 없음",
};
