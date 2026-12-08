// 팝오버 좌표·크기 계산 — 전부 **물리 픽셀**.
// 모니터 좌표·창 크기가 이미 물리라, 논리로 바꾸면 "어느 모니터의 배율로 나눌 것인가" 문제가 생긴다
// (트레이가 있는 화면과 창이 있던 화면의 배율이 다를 수 있음 — 혼합 배율 멀티모니터에서 창이 엉뚱한 곳에 뜨는 원인).

use super::{AppHandle, Runtime, WebviewWindow, TRAY_ID};

/// 팝오버와 메뉴바 사이 여백(논리 px). **0 = 메뉴바 경계에 딱 붙임**.
/// 네이티브 메뉴바 앱들(AdGuard 등)이 작업 영역 상단에 그대로 붙어 있어서, 몇 px 만 띄워도
/// 나란히 놓고 보면 혼자 처져 보인다(라이브 비교로 6 → 4 → 0 으로 좁혀 맞춘 값).
/// 그림자는 창 프레임 바깥에 그려지므로 붙여도 죽지 않는다.
pub(super) const TRAY_GAP: f64 = 0.0;
/// 화면 가장자리 최소 여백 — 트레이가 오른쪽 끝일 때 팝오버가 잘리지 않게.
pub(super) const SCREEN_MARGIN: f64 = 8.0;

/// 창 기본 크기(논리 px) — **tauri.conf.json 의 width/height 와 같아야 한다.**
/// 지금 창 크기를 읽지 않고 이 값을 기준으로 삼는 이유: 좁은 화면에서 한 번 줄인 뒤
/// 넓은 화면으로 옮겼을 때 원래 크기로 되돌아와야 하기 때문.
pub(super) const WINDOW_W: f64 = 420.0;
pub(super) const WINDOW_H: f64 = 640.0;

/// 사각형(물리 px): x, y, 너비, 높이.
pub(super) type Rect4 = (f64, f64, f64, f64);

fn tray_rect_physical(r: tauri::Rect, fallback_scale: f64) -> Rect4 {
    // macOS 의 tray-icon 은 물리 좌표를 준다. Logical 로 오는 경우만 배율을 곱하는데,
    // 이때 쓸 배율은 아직 어느 모니터인지 모르므로 주 모니터 배율로 근사한다.
    let (x, y) = match r.position {
        tauri::Position::Physical(v) => (v.x as f64, v.y as f64),
        tauri::Position::Logical(v) => (v.x * fallback_scale, v.y * fallback_scale),
    };
    let (w, h) = match r.size {
        tauri::Size::Physical(v) => (v.width as f64, v.height as f64),
        tauri::Size::Logical(v) => (v.width * fallback_scale, v.height * fallback_scale),
    };
    (x, y, w, h)
}

/// 트레이가 화면 하단(Windows 하단 작업표시줄 등)에 놓여 있는지 판별한다(순수 함수).
///
/// - 트레이 rect 와 화면(또는 작업 영역) 세로 범위가 있으면 트레이 중심이 세로 중앙 이하인지로 판정한다.
/// - 트레이 rect 가 없으면 상단 여백은 없고 하단 여백만 있는 작업 영역(하단 작업표시줄)일 때 true.
pub(super) fn tray_is_bottom(
    tray: Option<Rect4>,
    screen: Option<Rect4>,
    work: Option<Rect4>,
) -> bool {
    if let Some((_, ty, _, th)) = tray {
        if let Some((_, ry, _, rh)) = screen.or(work) {
            if rh > 0.0 {
                return ty + th / 2.0 >= ry + rh / 2.0;
            }
        }
        return false;
    }
    if let (Some((_, sy, _, sh)), Some((_, wy, _, wh))) = (screen, work) {
        let top_inset = wy - sy;
        let bottom_inset = (sy + sh) - (wy + wh);
        return top_inset <= 0.5 && bottom_inset > 0.5;
    }
    false
}

/// 팝오버 좌상단 위치를 계산한다 (순수 계산 — 테스트 가능). 전부 물리 px.
///
/// 가로는 트레이 아이콘 가운데, 세로는 트레이 위치에 따라 분기한다:
/// - 상단(macOS 메뉴바 · 상단 작업표시줄): 작업 영역 상단 = 메뉴바 바로 아래.
///   트레이 rect 의 아래쪽에 붙이면 상태 아이템 프레임이 메뉴바보다 내려오는 경우 팝오버가 처져 보인다.
/// - 하단(Windows 기본 작업표시줄): 작업 영역 하단 = 작업표시줄 위쪽 여백(`SCREEN_MARGIN`) 위.
///
/// 트레이도 작업 영역도 모르면 None — 이때는 창을 옮기지 않는다(엉뚱한 좌표로 화면 밖에
/// 두느니 있던 자리에 그대로 띄우는 게 낫다).
pub(super) fn popover_origin(
    tray: Option<Rect4>,
    win_w: f64,
    win_h: f64,
    screen: Option<Rect4>,
    work: Option<Rect4>,
    margin: f64,
) -> Option<(f64, f64)> {
    let gap = TRAY_GAP * margin;
    let pad = SCREEN_MARGIN * margin;
    let bottom = tray_is_bottom(tray, screen, work);

    let (x, y) = if bottom {
        match (tray, work) {
            // 가로 = 아이콘 중앙, 세로 = 하단 작업표시줄 바로 위.
            (Some((tx, _, tw, _)), Some((_, wy, _, wh))) => {
                (tx + tw / 2.0 - win_w / 2.0, wy + wh - win_h - pad)
            }
            // 작업 영역을 모르면 트레이 바로 위로(차선책).
            (Some((tx, ty, tw, _)), None) => (tx + tw / 2.0 - win_w / 2.0, ty - win_h - pad),
            // 트레이를 모르면 작업 영역 오른쪽 아래(작업표시줄 위).
            (None, Some((wx, wy, ww, wh))) => (wx + ww - win_w - pad, wy + wh - win_h - pad),
            (None, None) => return None,
        }
    } else {
        match (tray, work) {
            // 가로 = 아이콘 중앙, 세로 = 메뉴바 바로 아래.
            (Some((tx, _, tw, _)), Some((_, wy, _, _))) => (tx + tw / 2.0 - win_w / 2.0, wy + gap),
            // 작업 영역을 모르면 트레이 아래로(차선책).
            (Some((tx, ty, tw, th)), None) => (tx + tw / 2.0 - win_w / 2.0, ty + th + gap),
            // 트레이를 모르면 작업 영역 오른쪽 위(트레이가 사는 자리).
            (None, Some((wx, wy, ww, _))) => (wx + ww - win_w - pad, wy + gap),
            (None, None) => return None,
        }
    };

    // 상단 바(macOS 메뉴바)는 가로는 모니터 전체 기준으로 잘라 좌우 독에 밀리지 않게 하고,
    // 하단 작업표시줄이거나 트레이가 작업 영역 좌우 바깥(세로 작업표시줄 상/하단 모두)에 있으면
    // 작업 영역으로 잘라 작업표시줄과 겹치지 않게 한다.
    let tray_in_side_bar = match (tray, work) {
        (Some((tx, _, tw, _)), Some((wx, _, ww, _))) => {
            let cx = tx + tw / 2.0;
            cx < wx || cx >= wx + ww
        }
        _ => false,
    };
    let x_bounds = if bottom || tray_in_side_bar {
        work.or(screen)
    } else {
        screen.or(work)
    };
    let x = match x_bounds {
        Some((sx, _, sw, _)) => {
            let min_x = sx + pad;
            x.clamp(min_x, (sx + sw - win_w - pad).max(min_x))
        }
        None => x,
    };

    // 세로는 작업 영역으로 — 메뉴바·작업표시줄을 침범하지도, 화면 밖으로 밀리지도 않게.
    let y = match work.or(if bottom { screen } else { None }) {
        Some((_, wy, _, wh)) => {
            let min_y = if bottom { wy + pad } else { wy };
            let max_y = (wy + wh - win_h - pad).max(wy);
            y.clamp(min_y.min(max_y), max_y)
        }
        None => y,
    };

    Some((x, y))
}

/// 작업 영역에 들어가도록 창 높이를 정한다(물리 px). 순수 계산 — 테스트 가능.
///
/// 좌표만으로는 작업 영역보다 큰 고정 창을 다 보여줄 수 없다. 아래가 잘리면 팝오버 하단의
/// **승인/거부 버튼에 손이 닿지 않아 결제가 그대로 타임아웃**된다. 셸이 이미 내부 스크롤이라
/// 높이를 줄여도 내용은 다 볼 수 있으므로, 화면에 맞춰 줄이는 쪽이 옳다.
///
/// 최소 높이 하한을 두지 않는다. 하한을 두면 작업 영역이 그보다 작을 때 다시 아래가 잘려
/// 이 함수의 목적 자체가 무너진다 — "읽기 좋은 크기"보다 "승인 버튼에 닿는다"가 우선이다.
/// (실제로 작업 영역이 그 정도로 작은 Mac 은 없지만, 보장은 예외 없이 성립해야 한다.)
pub(super) fn fit_height(desired_h: f64, work_h: Option<f64>, margin: f64) -> f64 {
    let Some(wh) = work_h else {
        return desired_h;
    };
    let room = wh - SCREEN_MARGIN * margin * 2.0;
    // 값이 비정상(0 이하)이면 손대지 않는다.
    if room <= 0.0 {
        return desired_h;
    }
    desired_h.min(room)
}

/// 이번에 적용할 창 크기 (순수 계산 — 물리 px).
///
/// `grow` = 기본 크기로 되돌려도 되는가. 숨어 있다 뜨는 창(show)은 사용자가 보기 전에
/// 끝나므로 되돌려도 된다. **이미 보이는 창**은 다르다 — 승인 모달에 비번을 입력하는 중일
/// 수 있어, 굳이 키우면 버튼이 손 아래에서 움직인다. 그래서 그때는 화면에 안 들어가는
/// 경우(줄여야 하는 경우)에만 손대고 그 외엔 지금 크기를 그대로 둔다.
/// "키우지 않는다"는 **축마다** 성립해야 한다 — 높이만 제한하면, 2x 화면에서 1x 화면으로
/// 불러온 창이 옛 배율 너비(840px)를 그대로 달고 있게 된다.
pub(super) fn target_size(cur: Option<(f64, f64)>, want: (f64, f64), grow: bool) -> (f64, f64) {
    match cur {
        Some((cw, ch)) if !grow => (cw.min(want.0), ch.min(want.1)),
        _ => want,
    }
}

/// 점을 품는 모니터를 찾는다 (물리 좌표). 트레이가 있는 화면을 기준으로 잘라야
/// 창이 트레이와 다른 화면으로 튀지 않는다.
fn monitor_containing<R: Runtime>(app: &AppHandle<R>, x: f64, y: f64) -> Option<tauri::Monitor> {
    app.available_monitors().ok()?.into_iter().find(|m| {
        let p = m.position();
        let s = m.size();
        x >= p.x as f64
            && x < p.x as f64 + s.width as f64
            && y >= p.y as f64
            && y < p.y as f64 + s.height as f64
    })
}

/// 모니터 전체 경계 — 가로 클램프와 트레이가 어느 화면인지 찾는 데 쓴다.
fn monitor_rect(m: &tauri::Monitor) -> Rect4 {
    let p = m.position();
    let s = m.size();
    (p.x as f64, p.y as f64, s.width as f64, s.height as f64)
}

/// 작업 영역(메뉴바·독 제외). macOS 의 visibleFrame — 팝오버를 붙일 기준이자 세로 클램프.
fn work_rect(m: &tauri::Monitor) -> Rect4 {
    let w = m.work_area();
    (
        w.position.x as f64,
        w.position.y as f64,
        w.size.width as f64,
        w.size.height as f64,
    )
}

/// 팝오버를 트레이 아이콘 바로 아래로 옮긴다(필요하면 크기도 맞춘다).
/// `grow` 의 의미는 target_size 주석 참고 — 보이는 창을 불러올 때는 false.
pub(super) fn position_at_tray<R: Runtime>(app: &AppHandle<R>, win: &WebviewWindow<R>, grow: bool) {
    let primary = app.primary_monitor().ok().flatten();
    let primary_scale = primary.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);

    let tray = app
        .tray_by_id(TRAY_ID)
        .and_then(|t| t.rect().ok().flatten())
        .map(|r| tray_rect_physical(r, primary_scale));

    // 기준 화면 = 트레이가 놓인 화면(트레이는 메뉴바 안에 있으므로 '작업 영역'이 아니라
    // 모니터 전체 경계로 찾아야 한다). 트레이를 모르면 주 모니터(메뉴바가 있는 곳).
    let screen_monitor = tray
        .and_then(|(x, y, w, h)| monitor_containing(app, x + w / 2.0, y + h / 2.0))
        .or(primary);
    let scale = screen_monitor
        .as_ref()
        .map(|m| m.scale_factor())
        .unwrap_or(primary_scale);
    let work = screen_monitor.as_ref().map(work_rect);
    let screen = screen_monitor.as_ref().map(monitor_rect);

    // 크기·여백 상수는 논리 px 기준이라 대상 화면 배율만큼 키워 쓴다.
    // 낮은 화면이면 먼저 줄여서 아래가 잘리지 않게 한다(셸이 내부 스크롤이라 내용은 다 보인다).
    // 넓은 화면으로 옮기면 다시 기본 크기로 돌아온다 — 그래서 지금 크기가 아니라 상수 기준.
    let want = (
        WINDOW_W * scale,
        fit_height(WINDOW_H * scale, work.map(|(_, _, _, wh)| wh), scale),
    );
    let cur = win
        .outer_size()
        .ok()
        .map(|s| (s.width as f64, s.height as f64));
    let (win_w, win_h) = target_size(cur, want, grow);

    // 너비까지 함께 비교해야 한다 — 높이만 보면, 배율이 다른 화면으로 옮겨 목표 높이가
    // 우연히 같아진 경우(예: 2x 에서 줄어든 높이 == 1x 기본 높이) 호출을 건너뛰어
    // 너비가 옛 배율 그대로 남는다. 그러면 위치 계산(win_w 전제)과 실제 창이 어긋난다.
    let needs_resize = match cur {
        Some((cw, ch)) => (cw - win_w).abs() > 0.5 || (ch - win_h).abs() > 0.5,
        None => true,
    };
    let target_pos = popover_origin(tray, win_w, win_h, screen, work, scale);
    // Windows 혼합 배율 멀티모니터에서는 먼저 대상 모니터로 이동해 WM_DPICHANGED 를 끝낸 뒤
    // 최종 물리 크기와 좌표를 적용해야 Windows 가 창을 한 번 더 확대하는 현상을 피할 수 있다.
    // 배율이 달라지는 이동이면 grow=false 로 이동 전 needs_resize 가 false 여도 재보정한다.
    #[cfg(target_os = "windows")]
    {
        let scale_changed = win
            .scale_factor()
            .ok()
            .is_none_or(|cur_scale| (cur_scale - scale).abs() > 0.01);
        if let Some((x, y)) = target_pos {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        }
        if needs_resize || scale_changed {
            let _ = win.set_size(tauri::PhysicalSize::new(win_w, win_h));
            if let Some((x, y)) = target_pos {
                let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if needs_resize {
            let _ = win.set_size(tauri::PhysicalSize::new(win_w, win_h));
        }
        if let Some((x, y)) = target_pos {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }
}
