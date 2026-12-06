// 큰 창 공용 조각 — 홈 기준으로 통일, 창을 꽉 채운다.
//
// 문법 하나로 모든 페이지를 그린다:
//   - 고른 항목은 선이 아니라 **회색 둥근 면**(`Selectable`). 목록 사이 구분선은 아주 옅게, 묶음 머리엔 선을 긋지 않는다.
//   - 상태는 작은 색 꼬리표(`Tag`) — 초록(나감)·빨강(문제)·회색(대기·안 나감). 보라는 돈이 걸린 곳(게이지·열린 작업)에만.
//   - 도구는 둥근 아이콘 단추(`IconButton`).
//   - 열 폭에 상한을 두지 않는다 — 넓어지면 목록·상세 단이 늘어난다(기본 960×720 의 모습은 그대로).

export {
  useWidth,
  usePref,
  ink,
  inkSoft,
  muted,
  faint,
  sunken,
  hairline,
  PageTitle,
  Eyebrow,
  Selectable,
  Tag,
  IconButton,
  FactRow,
  RailPage,
  Skel,
  useDelayed,
} from "./win/base";

export { RenameField, Gauge, GhostButton, Addr } from "./win/widgets";
