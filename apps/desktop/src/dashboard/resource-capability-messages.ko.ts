import type { resourceCapabilityMessagesEn } from "@/dashboard/resource-capability-messages";
import type { Widen } from "@/locale/localized-catalog";

export const resourceCapabilityMessagesKo: Widen<
  typeof resourceCapabilityMessagesEn
> = {
  label: "리소스 제어",
  description:
    "이 컴퓨터에서 ARC가 적용할 수 있는 제어입니다. ARC는 실행 중인 작업을 제한하지 않고 새 작업을 대기시켜 시스템을 보호합니다.",
  control: {
    hard_ram_limit: "하드 메모리 제한",
    hard_process_group_limit: "하드 프로세스 그룹 제한",
    process_group_control: "작업 프로세스 중지",
    admission_priority_control: "승인 및 우선순위 제어",
  },
  supported: "지원됨",
  partial: "부분 지원: 식별 확인 후 OS 신호",
};
