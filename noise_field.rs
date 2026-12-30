//! 噪域（BlockArea / Noise Field）独立原理实现
//! ============================================================================
//! 本文件从 OpPhilon 的 `src/play/noise.rs` + `src/play/noise.glsl` 抽离核心算法，
//! 只依赖 Rust 标准库，不引用项目内任何模块，也不需要 serde / macroquad / 图形上下文。
//! 目的是把「谱面数据 -> 几何变换 -> 遮罩合成 -> 触控拦截 -> 屏幕后处理」整条
//! 管线以可读的形式讲清楚；GPU 调用点用 `Gpu` trait 表示，纹理与材质名保留原义。
//!
//! 一、整体管线（每帧一次）
//! ----------------------------------------------------------------------------
//!   谱面 JSON (blockAreaList / BlockAreaList)
//!        │  解析：区分官方 BlockAreaList 与 rpe-next v220，统一为「矩形 + 事件轨」
//!        ▼
//!   Field::update(t, mirror, contacts)
//!        │  1. 按时间窗口筛选可见区域（前缀最大值 + 二分，支持任意方向 seek）
//!        │  2. 逐区域采样事件轨，求出 OBB（中心、半尺寸、旋转角、阶段、是否反转）
//!        │  3. 用 OBB 做命中测试；按「普通/反转」奇偶规则决定触控是否被吞掉
//!        ▼
//!   Mask Pass（离屏 800×450）
//!        │  R=Active、G=Ready、B=Disabled 三通道编码；反转块用 XOR 混合相减
//!        ▼
//!   Frame Snapshot（整屏 grab_screen，位于所有谱面/HUD 绘制之后）
//!        │  Shader 以遮罩扰动 UV 采样快照，叠加噪声、火花、边缘辉光、触控增亮
//!        ▼
//!   最终屏幕 = 原始帧 + 噪域后处理（只覆盖遮罩非零区域）
//!
//! 二、关键设计结论
//! ----------------------------------------------------------------------------
//! 1. 噪域是「最顶层屏幕后处理」：先画完背景、判定线、音符、特效、HUD，再抓整屏
//!    作为折射源，因此噪域能扭曲屏幕上所有已绘制内容；暂停/倒计时在其后绘制，
//!    不会被折射。
//! 2. 两种格式共存但坐标/时间基准不同：
//!    - 官方：秒 + 屏幕百分比 + 锚点式 scale/rotate 事件链 + 绝对 move 目标；
//!    - rpe-next：全局 BPM 拍 + 1350×900 画布坐标 + 5 条独立仿射事件轨；
//!    二者最终都统一为同一个 `Block`（屏幕像素 OBB + 阶段 + 反转标志）。
//! 3. 「减区」的本质是布尔异或：混合方程
//!        dst' = src*(1-dst) + dst*(1-src)
//!    在二值遮罩上恰好等于 src XOR dst，且可交换、可自反（偶次抵消）。
//! 4. 触控判定与画面绘制分别计数：官方按「反转次数为奇数」，rpe-next 在
//!    `ignoreTripleInversion` 下按「反转次数恰为 1」，因此三层以上反转重叠时
//!    显示与判定可能不一致；捕获采用锁存，按住的触点不会反复触发。

// ============================================================================
// 0. 基础数学
// ============================================================================
pub mod math {
    use std::ops::{Add, AddAssign, Mul, Neg, Sub};

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Vec2 {
        pub x: f32,
        pub y: f32,
    }
    impl Vec2 {
        pub const ZERO: Self = Self { x: 0., y: 0. };
        pub const ONE: Self = Self { x: 1., y: 1. };
        pub fn new(x: f32, y: f32) -> Self { Self { x, y } }
        pub fn from_angle(rad: f32) -> Self { Self { x: rad.cos(), y: rad.sin() } }
        pub fn dot(self, o: Self) -> f32 { self.x * o.x + self.y * o.y }
        /// 2D 叉积的标量形式：x1*y2 - y1*x2
        pub fn perp_dot(self, o: Self) -> f32 { self.x * o.y - self.y * o.x }
        /// 逆时针旋转 90°
        pub fn perp(self) -> Self { Self { x: -self.y, y: self.x } }
        pub fn abs(self) -> Self { Self { x: self.x.abs(), y: self.y.abs() } }
        pub fn length(self) -> f32 { self.dot(self).sqrt() }
        pub fn rotate(self, rad: f32) -> Self {
            let (s, c) = rad.sin_cos();
            Self { x: c * self.x - s * self.y, y: s * self.x + c * self.y }
        }
    }
    impl Add for Vec2 {
        type Output = Self;
        fn add(self, o: Self) -> Self { Self::new(self.x + o.x, self.y + o.y) }
    }
    impl Sub for Vec2 {
        type Output = Self;
        fn sub(self, o: Self) -> Self { Self::new(self.x - o.x, self.y - o.y) }
    }
    impl Mul<f32> for Vec2 {
        type Output = Self;
        fn mul(self, s: f32) -> Self { Self::new(self.x * s, self.y * s) }
    }
    impl Mul for Vec2 {
        type Output = Self;
        fn mul(self, o: Self) -> Self { Self::new(self.x * o.x, self.y * o.y) }
    }
    impl Neg for Vec2 {
        type Output = Self;
        fn neg(self) -> Self { Self::new(-self.x, -self.y) }
    }
    impl AddAssign for Vec2 {
        fn add_assign(&mut self, o: Self) { self.x += o.x; self.y += o.y; }
    }

    /// 逻辑画布（y 向下，左上角为 origin 的窗口坐标系）。
    /// 实际项目里 `bounds()` 会随窗口宽高比扩展 1600×900 设计区，避免留黑边。
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
    impl Rect {
        pub fn point(self) -> Vec2 { Vec2::new(self.x, self.y) }
        pub fn right(self) -> f32 { self.x + self.w }
        pub fn bottom(self) -> f32 { self.y + self.h }
        pub fn center(self) -> Vec2 { Vec2::new(self.x + self.w * 0.5, self.y + self.h * 0.5) }
    }

    /// 2D 仿射矩阵：[a b tx; c d ty; 0 0 1]，列向量右乘。
    /// 复合顺序 `self.mul(o)` 表示先做 o 再做 self。
    #[derive(Clone, Copy, Debug)]
    pub struct Affine { pub a: f64, pub b: f64, pub tx: f64, pub c: f64, pub d: f64, pub ty: f64 }
    impl Affine {
        pub const IDENTITY: Self = Self { a: 1., b: 0., tx: 0., c: 0., d: 1., ty: 0. };
        pub fn apply(self, p: (f64, f64)) -> (f64, f64) {
            (self.a * p.0 + self.b * p.1 + self.tx,
             self.c * p.0 + self.d * p.1 + self.ty)
        }
        pub fn mul(self, o: Self) -> Self {
            Self {
                a: self.a * o.a + self.b * o.c,
                b: self.a * o.b + self.b * o.d,
                tx: self.a * o.tx + self.b * o.ty + self.tx,
                c: self.c * o.a + self.d * o.c,
                d: self.c * o.b + self.d * o.d,
                ty: self.c * o.tx + self.d * o.ty + self.ty,
            }
        }
        /// 绕 anchor 旋转 delta_deg 度（画布 y 向上坐标系）。
        pub fn rotate_about(delta_deg: f64, anchor: (f64, f64)) -> Self {
            let (sin, cos) = delta_deg.to_radians().sin_cos();
            Self { a: cos, b: sin, tx: anchor.0 - cos * anchor.0 - sin * anchor.1,
                   c: -sin, d: cos, ty: anchor.1 + sin * anchor.0 - cos * anchor.1 }
        }
        /// 沿单轴以 anchor 为不动点缩放 from -> to；from≈0 时视为不缩放。
        pub fn scale_about(axis_x: bool, from: f64, to: f64, anchor: (f64, f64)) -> Self {
            let ratio = to / from;
            let s = if from == 0. || !ratio.is_finite() { 1. } else { ratio };
            if axis_x {
                Self { a: s, b: 0., tx: anchor.0 * (1. - s), c: 0., d: 1., ty: 0. }
            } else {
                Self { a: 1., b: 0., tx: 0., c: 0., d: s, ty: anchor.1 * (1. - s) }
            }
        }
    }
}

// ============================================================================
// 1. 缓动曲线
// ============================================================================
pub mod easing {
    /// 官方原生缓动：0=线性，13=HoldStart(恒 0)，14=JumpToEnd(恒 1)，
    /// 1..12 按 `n = 2 + (kind-1)/3`，`kind % 3` 决定 In / Out / InOut。
    /// 原生引擎查 101 点表并在相邻采样间线性插值，这里保留同一近似。
    pub fn native(kind: i32, t: f32) -> f32 {
        let x = t.clamp(0., 1.) * 100.;
        let i = (x as usize).min(99);
        let sample = |k: i32, u: f32| -> f32 {
            match k {
                0 => u,
                13 => 0.,
                14 => 1.,
                _ => {
                    let n = 2 + (k - 1) / 3;
                    match k % 3 {
                        1 => u.powi(n),
                        2 => 1. - (1. - u).powi(n),
                        _ if u < 0.5 => 0.5 * (u * 2.).powi(n),
                        _ => 1. - 0.5 * (2. - 2. * u).powi(n),
                    }
                }
            }
        };
        let k = if (0..=14).contains(&kind) { kind } else { 0 };
        sample(k, i as f32 / 100.) + (sample(k, (i + 1) as f32 / 100.) - sample(k, i as f32 / 100.)) * (x - i as f32)
    }

    /// rpe-next 事件缓动（1..=29）。每族的 (family, direction) 决定基函数与
    /// In(0) / Out(1) / InOut(2) 变换；这里直接以 f64 求值。
    pub fn next(id: u8, p: f64) -> f64 {
        use std::f64::consts::PI;
        let (family, dir): (i32, i32) = match id {
            1 => return p,
            2 => (1, 1), 3 => (1, 0), 4 => (2, 1), 5 => (2, 0),
            6 => (1, 2), 7 => (2, 2),
            8 => (3, 1), 9 => (3, 0), 10 => (4, 1), 11 => (4, 0), 12 => (3, 2), 13 => (4, 2),
            14 => (5, 1), 15 => (5, 0), 16 => (6, 1), 17 => (6, 0), 18 => (7, 1), 19 => (7, 0),
            20 => (8, 1), 21 => (8, 0), 22 => (7, 2), 23 => (8, 2),
            24 => (9, 1), 25 => (9, 0), 26 => (10, 1), 27 => (10, 0), 28 => (10, 2), 29 => (9, 2),
            _ => return p,
        };
        let bounce_out = |x: f64| {
            let (shift, offset) = if x < 4. / 11. { (0., 0.) }
                else if x < 8. / 11. { (6. / 11., 0.75) }
                else if x < 10. / 11. { (9. / 11., 0.9375) }
                else { (21. / 22., 0.984375) };
            121. / 16. * (x - shift).powi(2) + offset
        };
        let inside = |x: f64| match family {
            1 => 1. - (x * PI / 2.).cos(),
            2..=5 => x.powi(family),
            6 => if x == 0. { 0. } else { 2_f64.powf(10. * (x - 1.)) },
            7 => 1. - (1. - x * x).abs().sqrt(),
            8 => x * x * ((1.70158 + 1.) * x - 1.70158),
            9 => if x == 0. || x == 1. { x } else { -2_f64.powf(10. * x - 10.) * ((10. * x - 10.75) * 2. * PI / 3.).sin() },
            10 => 1. - bounce_out(1. - x),
            _ => x,
        };
        match dir {
            0 => inside(p),
            1 => 1. - inside(1. - p),
            _ if family == 8 => {
                let k = 1.70158 * 1.525;
                if p < 0.5 { let x = 2. * p; x * x * ((k + 1.) * x - k) / 2. }
                else { let x = 2. * p - 2.; (x * x * ((k + 1.) * x + k) + 2.) / 2. }
            }
            _ if family == 9 => {
                if p == 0. || p == 1. { p }
                else {
                    let wave = ((20. * p - 11.125) * 2. * PI / 4.5).sin() / 2.;
                    if p < 0.5 { -2_f64.powf(20. * p - 10.) * wave }
                    else { 2_f64.powf(10. - 20. * p) * wave + 1. }
                }
            }
            _ => if p < 0.5 { inside(2. * p) / 2. } else { 1. - inside(2. - 2. * p) / 2. },
        }
    }

    /// 三次贝塞尔：先二分求 x(u)=progress 的参数 u，再取 y(u)。
    /// 注意求的是 x(t)，不是把 progress 直接当参数 t（控制点不量化）。
    pub fn bezier_y(progress: f64, points: [f64; 4]) -> f64 {
        let [x1, y1, x2, y2] = points;
        let component = |u: f64, a: f64, b: f64| 3. * u * (1. - u).powi(2) * a + 3. * u * u * (1. - u) * b + u.powi(3);
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.;
            if component(mid, x1, x2) < progress { lo = mid; } else { hi = mid; }
        }
        component((lo + hi) / 2., y1, y2)
    }
}

// ============================================================================
// 2. 拍 -> 秒（rpe-next 用全局 BPMList，不用判定线 bpmfactor / 音频 offset）
// ============================================================================
pub mod tempo {
    /// 有理拍 [整数拍, 分子, 分母]，分母必须 > 0。
    #[derive(Clone, Copy, Debug)]
    pub struct Beat(pub [i64; 3]);
    impl Beat {
        pub fn value(self) -> Result<f64, String> {
            if self.0[2] <= 0 { return Err("invalid beat denominator".into()); }
            Ok(self.0[0] as f64 + self.0[1] as f64 / self.0[2] as f64)
        }
    }

    /// 分段积分：`sec(beat) = sec(b_i) + (beat - b_i) * 60 / bpm_i`，
    /// 其中 `b_i` 是不超过 beat 的最后一个 BPM 变更拍。
    #[derive(Clone, Debug)]
    pub struct Tempo(Vec<(f64, f64, f64)>); // (beat, bpm, seconds_at_beat)
    impl Tempo {
        pub fn new(entries: impl IntoIterator<Item = (f64, f64)>) -> Result<Self, String> {
            let mut entries: Vec<_> = entries.into_iter().collect();
            if entries.is_empty() { return Err("empty BPMList".into()); }
            if entries.iter().any(|&(b, bpm)| !b.is_finite() || !bpm.is_finite() || bpm <= 0.) {
                return Err("invalid BPMList".into());
            }
            entries.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut out = Vec::with_capacity(entries.len());
            let mut seconds = entries[0].0 * 60. / entries[0].1;
            for (i, &(beat, bpm)) in entries.iter().enumerate() {
                if i != 0 { seconds += (beat - entries[i - 1].0) * 60. / entries[i - 1].1; }
                out.push((beat, bpm, seconds));
            }
            Ok(Self(out))
        }
        pub fn seconds(&self, beat: f64) -> f64 {
            let i = self.0.partition_point(|e| e.0 <= beat).saturating_sub(1);
            let (b, bpm, sec) = self.0[i];
            sec + (beat - b) * 60. / bpm
        }
        pub fn time(&self, beat: Beat) -> Result<f64, String> { Ok(self.seconds(beat.value()?)) }
    }
}

// ============================================================================
// 3. 统一输出：屏幕空间的旋转矩形（OBB）
// ============================================================================
pub mod block {
    use crate::math::Vec2;

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
    pub enum Phase { Disabled, Ready, Active }

    #[derive(Clone, Copy, Debug)]
    pub struct Block {
        pub center: Vec2,     // 屏幕像素中心（y 向下）
        pub half: Vec2,       // 局部 x/y 半边长
        pub axis: Vec2,       // 局部 x 轴单位向量 = (cos angle, sin angle)
        pub angle: f32,       // 弧度（y 向下坐标系）
        pub phase: Phase,     // 决定遮罩通道：R / G / B
        pub opacity: f32,     // 官方格式 0.5s 淡入使用；rpe-next 恒 1
        pub subtract: bool,   // 反转块（减区）
        pub next: bool,       // 来自 rpe-next，决定反转计数规则
    }
    impl Block {
        /// OBB 命中测试：把点投影到旋转后的两条局部轴上，分别不超过 half.x / half.y。
        pub fn contains(&self, p: Vec2) -> bool {
            let d = p - self.center;
            d.dot(self.axis).abs() <= self.half.x
                && d.perp_dot(self.axis).abs() <= self.half.y
        }
        /// 轴对齐包围盒粗剔除：旋转矩形的 AABB 半尺寸 = |axis|*half.x + |axis.perp()|*half.y。
        pub fn aabb_half(&self) -> Vec2 {
            self.axis.abs() * self.half.x + self.axis.perp().abs() * self.half.y
        }
        /// 遮罩通道颜色（R=启用，G=预警，B=禁用），alpha 恒 1 保证二值 XOR。
        pub fn mask_color(&self) -> (f32, f32, f32, f32) {
            let v = self.opacity;
            match self.phase {
                Phase::Active => (v, 0., 0., 1.),
                Phase::Ready => (0., v, 0., 1.),
                Phase::Disabled => (0., 0., v, 1.),
            }
        }
    }
}

// ============================================================================
// 4. 官方 BlockAreaList：秒 + 屏幕百分比 + 锚点事件链
// ============================================================================
pub mod official {
    use crate::{block::{Block, Phase}, easing, math::{Rect, Vec2}};

    #[derive(Clone, Copy, Debug)]
    pub struct Point { pub x: f32, pub y: f32 }
    impl Point {
        /// 百分比 -> 当前逻辑画布像素；官方百分比基于整屏，y 向上（左下原点）。
        pub fn px(self, canvas: Rect) -> Vec2 { Vec2::new(self.x * canvas.w, self.y * canvas.h) }
        /// 把 (x, y) 当普通二维向量（缩放系数、锚点位移）。
        pub fn v(self) -> Vec2 { Vec2::new(self.x, self.y) }
    }
    #[derive(Clone, Copy, Debug)]
    pub struct RotateEvent { pub anchor: Point, pub time: f32, pub ease_type: i32, pub rotation: f32 }
    #[derive(Clone, Copy, Debug)]
    pub struct MoveEvent { pub end_position: Point, pub time: f32, pub ease_type_x: i32, pub ease_type_y: i32 }
    #[derive(Clone, Copy, Debug)]
    pub struct ScaleEvent { pub anchor: Point, pub time: f32, pub ease_type_x: i32, pub ease_type_y: i32, pub scale: Point }

    #[derive(Clone, Debug)]
    pub struct Area {
        pub bottom_left_percentage: Point,
        pub top_right_percentage: Point,
        pub appear_time: f32,
        pub enable_time: f32,
        pub disable_time: f32,
        pub disappear_time: f32,
        pub is_subtract: bool,
        pub rotate_events: Vec<RotateEvent>,
        pub move_events: Vec<MoveEvent>,
        pub scale_events: Vec<ScaleEvent>,
    }

    /// `last index whose time <= t`（等价官方 FindCurrentEventIndex）。
    /// 用 partition_point 二分；首事件之前返回 None，之后取最后一个。
    fn last_index<T>(events: &[T], t: f32, time: impl Fn(&T) -> f32) -> Option<usize> {
        events.partition_point(|k| time(k) <= t).checked_sub(1)
    }
    /// 归一化当前段进度；若下一关键帧时间不大于当前，则直接取 1（保持末值）。
    fn norm(cur: f32, next: f32, t: f32) -> f32 {
        if next <= cur { 1. } else { (t - cur) / (next - cur) }
    }
    /// 官方 SafeDiv：分母接近 0 时比例为 1，避免除零把中心甩飞。
    fn scale_div(next: f32, current: f32) -> f32 {
        if current.abs() < f32::from_bits(8) { 1. } else { next / current }
    }
    fn scale_center(center: Vec2, anchor: Vec2, next: Vec2, current: Vec2) -> Vec2 {
        anchor + Vec2::new(scale_div(next.x, current.x), scale_div(next.y, current.y)) * (center - anchor)
    }
    fn rotate_center(center: Vec2, anchor: Vec2, delta_deg: f32) -> Vec2 {
        anchor + (center - anchor).rotate(delta_deg.to_radians())
    }

    impl Area {
        /// 当前缩放向量：首事件前为 (1,1)，末事件后保持末值，段内按当前关键帧的
        /// ease_type_x / ease_type_y 分别插值。
        pub fn scale_at(&self, t: f32) -> Vec2 {
            let ev = &self.scale_events;
            match last_index(ev, t, |e| e.time) {
                None => Vec2::ONE,
                Some(i) if i + 1 >= ev.len() => ev[i].scale.v(),
                Some(i) => {
                    let (cur, next) = (&ev[i], &ev[i + 1]);
                    let p = norm(cur.time, next.time, t);
                    Vec2::new(
                        cur.scale.x + easing::native(cur.ease_type_x, p) * (next.scale.x - cur.scale.x),
                        cur.scale.y + easing::native(cur.ease_type_y, p) * (next.scale.y - cur.scale.y),
                    )
                }
            }
        }
        pub fn rotation_at(&self, t: f32) -> f32 {
            let ev = &self.rotate_events;
            match last_index(ev, t, |e| e.time) {
                None => 0.,
                Some(i) if i + 1 >= ev.len() => ev[i].rotation,
                Some(i) => {
                    let (cur, next) = (&ev[i], &ev[i + 1]);
                    let p = easing::native(cur.ease_type, norm(cur.time, next.time, t));
                    cur.rotation + p * (next.rotation - cur.rotation)
                }
            }
        }
        /// 绝对移动目标（画布像素）；首事件前 None，末事件后保持末目标。
        pub fn move_center(&self, t: f32, canvas: Rect) -> Option<Vec2> {
            let ev = &self.move_events;
            let i = last_index(ev, t, |e| e.time)?;
            let cur = &ev[i];
            let point = match ev.get(i + 1) {
                Some(next) => {
                    let p = norm(cur.time, next.time, t);
                    Point {
                        x: cur.end_position.x + easing::native(cur.ease_type_x, p) * (next.end_position.x - cur.end_position.x),
                        y: cur.end_position.y + easing::native(cur.ease_type_y, p) * (next.end_position.y - cur.end_position.y),
                    }
                }
                None => cur.end_position,
            };
            Some(point.px(canvas))
        }

        /// 官方锚点变换的核心：
        ///   1) 从 base 中心出发，重放所有「已完成」的 scale/rotate 关键帧增量
        ///      Δcenter = anchor + M(anchor, from→to) · (center - anchor)；
        ///   2) 再叠加当前段的插值增量；
        ///   3) 最后才加上绝对 move 位移 (move_center - base)。
        /// 首关键帧只设定形状/角度初值，不应让中心绕锚点跳动（故只重放 k<i 与当前段）。
        pub fn transform(&self, t: f32, canvas: Rect) -> (Vec2, Vec2, f32) {
            let bl = self.bottom_left_percentage.px(canvas);
            let tr = self.top_right_percentage.px(canvas);
            let base_size = tr - bl;
            let base = (bl + tr) * 0.5;
            let scale = self.scale_at(t);
            let rotation = self.rotation_at(t);

            let mut center = base;
            if let Some(i) = last_index(&self.scale_events, t, |e| e.time) {
                for k in 0..i {
                    let cur = &self.scale_events[k];
                    center = scale_center(center, cur.anchor.px(canvas),
                                          self.scale_events[k + 1].scale.v(), cur.scale.v());
                }
                if i + 1 < self.scale_events.len() {
                    let cur = &self.scale_events[i];
                    center = scale_center(center, cur.anchor.px(canvas), scale, cur.scale.v());
                }
            }
            if let Some(i) = last_index(&self.rotate_events, t, |e| e.time) {
                for k in 0..i {
                    let cur = &self.rotate_events[k];
                    center = rotate_center(center, cur.anchor.px(canvas),
                                           self.rotate_events[k + 1].rotation - cur.rotation);
                }
                if i + 1 < self.rotate_events.len() {
                    let cur = &self.rotate_events[i];
                    center = rotate_center(center, cur.anchor.px(canvas), rotation - cur.rotation);
                }
            }
            if let Some(m) = self.move_center(t, canvas) { center += m - base; }
            let half = Vec2::new((base_size.x * scale.x).abs(), (base_size.y * scale.y).abs()) * 0.5;
            (center, half, rotation)
        }

        /// 采样成屏幕 OBB。包含：可见时间窗、三阶段、0.5s 淡入规则、
        /// y-up -> y-down 翻转、Mirror 镜像、AABB 粗剔除。
        pub fn at(&self, t: f32, mirror: bool, canvas: Rect) -> Option<Block> {
            if t < self.appear_time || t >= self.disappear_time { return None; }
            let phase = if t >= self.enable_time && t < self.disable_time { Phase::Active }
                else if t >= self.enable_time - 0.5 && t < self.enable_time { Phase::Ready }
                else { Phase::Disabled };
            // 原版 InitialDisabledBlockShow：若出现时已处于 Active，则不做淡入；
            // 否则在禁用阶段按 (t - appear) * 2 在 0.5s 内淡入。
            let fades_in = !(self.appear_time >= self.enable_time && self.appear_time < self.disable_time);
            let opacity = if phase == Phase::Active || !fades_in { 1. }
                else { ((t - self.appear_time) * 2.).clamp(0., 1.) };
            let (mut center, half, angle_deg) = self.transform(t, canvas);
            if half.x == 0. || half.y == 0. { return None; }

            center.y = canvas.h - center.y;   // y 向上 -> y 向下
            center += canvas.point();         // 加上画布左上角偏移
            let mut angle = -angle_deg.to_radians();
            if mirror {
                center.x = 2. * canvas.x + canvas.w - center.x;
                angle = -angle;
            }
            let axis = Vec2::from_angle(angle);
            let limit = axis.abs() * half.x + axis.perp().abs() * half.y;
            if center.x + limit.x < canvas.x || center.y + limit.y < canvas.y
                || center.x - limit.x > canvas.right() || center.y - limit.y > canvas.bottom()
            { return None; }
            Some(Block { center, half, axis, angle, phase, opacity,
                         subtract: self.is_subtract, next: false })
        }
    }
}

// ============================================================================
// 5. rpe-next v220：拍时间 + 1350×900 画布 + 5 条独立仿射轨
// ============================================================================
pub mod rpe_next {
    use crate::{
        block::{Block, Phase}, easing,
        math::{Affine, Rect, Vec2},
        tempo::{Beat, Tempo},
    };
    use std::f64::consts::PI;

    const EPS: f64 = 1e-9;
    pub const CANVAS_W: f64 = 1350.;
    pub const CANVAS_H: f64 = 900.;

    #[derive(Clone, Copy, Debug)]
    pub struct Position { pub x: f64, pub y: f64 }

    /// `readyFlash`：缺省/true = 0.5 秒，false = 0，数字 = 指定秒数（毫秒量化）。
    #[derive(Clone, Copy, Debug, Default)]
    pub enum ReadyFlash { #[default] HalfSecond, None, Seconds(f64) }
    impl ReadyFlash {
        pub fn seconds(self) -> f64 {
            match self { Self::HalfSecond | Self::None => if matches!(self, Self::HalfSecond) { 0.5 } else { 0. },
                         Self::Seconds(v) => (v.max(0.) * 1000.).round() / 1000. }
        }
    }

    /// Flag 兼容布尔与 0/1 数字（缺省 false）。
    #[derive(Clone, Copy, Debug, Default)]
    pub enum Flag { #[default] Absent, Bool(bool), Num(u8) }
    impl Flag {
        pub fn get(self) -> Result<bool, String> {
            match self {
                Self::Absent => Ok(false),
                Self::Bool(v) => Ok(v),
                Self::Num(v) if v <= 1 => Ok(v == 1),
                Self::Num(_) => Err("flag must be 0/1 or boolean".into()),
            }
        }
    }

    #[derive(Clone, Debug)]
    pub struct Event {
        pub start_time: Beat, pub end_time: Beat,
        pub start: f64, pub end: f64,
        pub easing_type: u8,         // 1..=29，默认 1
        pub easing_left: f64, pub easing_right: f64, // 默认 0..1，缓动子区间裁切
        pub bezier: Flag,
        pub bezier_points: [f64; 4], // 默认 [0,0,1,1]
        pub inst: Flag,              // 瞬时事件，要求 start == end
        pub anchor: Option<Position>,
        pub transform_start: Option<f64>, // 相对变换的基准值，默认取 event.start
        pub transform_end: Option<f64>,   // 默认取 event.end
        pub transform_step: bool,         // 瞬时累计步，供事件链衔接
    }
    #[derive(Clone, Debug)]
    pub struct Interval { pub start_time: Beat, pub end_time: Beat, pub ready_flash: ReadyFlash }
    #[derive(Clone, Debug)]
    pub struct AreaData {
        pub bottom_left: Position, pub top_right: Position,
        pub appear_time: Beat, pub disappear_time: Beat,
        pub is_invert: bool,
        pub active_intervals: Vec<Interval>,
        pub move_x_events: Vec<Event>, pub move_y_events: Vec<Event>,
        pub rotate_events: Vec<Event>,
        pub scale_x_events: Vec<Event>, pub scale_y_events: Vec<Event>,
    }

    /// 5 条轨道的语义：
    /// - MoveX / MoveY：无锚点，只产生平移增量，fallback 为初始中心坐标；
    /// - Rotate / ScaleX / ScaleY：有锚点，产生相对变换矩阵，fallback 为 0 / 1 / 1。
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Axis { Move, X, Y, Rotate }
    impl Axis {
        fn anchored(self) -> bool { !matches!(self, Self::Move) }
        fn relative(self, from: f64, to: f64, anchor: Position) -> Affine {
            match self {
                Self::Move => Affine::IDENTITY,
                Self::Rotate => Affine::rotate_about(to - from, (anchor.x, anchor.y)),
                Self::X => Affine::scale_about(true, from, to, (anchor.x, anchor.y)),
                Self::Y => Affine::scale_about(false, from, to, (anchor.x, anchor.y)),
            }
        }
    }

    struct TimedEvent { data: Event, start: f64, end: f64, prefix: Affine }
    struct Track { events: Vec<TimedEvent>, axis: Axis, fallback: f64 }

    impl Track {
        /// 把拍转成秒，校验事件合法性，按 start 稳定排序，并预计算每条事件的
        /// `prefix`：之前所有已完成事件的累计仿射变换。
        fn new(mut events: Vec<Event>, axis: Axis, fallback: f64,
               center: Position, tempo: &Tempo) -> Result<Self, String> {
            let mut timed = Vec::with_capacity(events.len());
            for data in events.drain(..) {
                let start = tempo.time(data.start_time)?;
                let end = tempo.time(data.end_time)?;
                if start > end { return Err("event starts after its end".into()); }
                if !data.start.is_finite() || !data.end.is_finite() { return Err("non-finite value".into()); }
                if !(1..=29).contains(&data.easing_type) { return Err("easingType must be 1..29".into()); }
                if !(0. <= data.easing_left && data.easing_right <= 1. && data.easing_left < data.easing_right) {
                    return Err("invalid easing bounds".into());
                }
                if data.inst.get()? && data.start != data.end { return Err("inst requires zero duration".into()); }
                if data.bezier.get()? {
                    let [x1, _, x2, _] = data.bezier_points;
                    if !data.bezier_points.iter().all(|v| v.is_finite())
                        || !(0. ..=1.).contains(&x1) || !(0. ..=1.).contains(&x2)
                    { return Err("invalid bezierPoints".into()); }
                }
                if axis.anchored() {
                    let a = data.anchor.ok_or("missing transform anchor")?;
                    if !a.x.is_finite() || !a.y.is_finite() { return Err("invalid anchor".into()); }
                }
                timed.push(TimedEvent { data, start, end, prefix: Affine::IDENTITY });
            }
            // 稳定排序保留零时长累计步的书写顺序
            timed.sort_by(|a, b| a.start.total_cmp(&b.start));
            for i in 1..timed.len() {
                let (before, after) = timed.split_at_mut(i);
                let prev = &before[i - 1];
                let next = &mut after[0];
                let chain = axis.anchored() && prev.start == next.start
                    && prev.start == prev.end && prev.data.transform_step;
                if !(next.start >= prev.end && (next.start != prev.start || chain)) {
                    return Err("overlapping events".into());
                }
                if axis.anchored() {
                    let anchor = prev.data.anchor.unwrap_or(center);
                    let from = prev.data.transform_start.unwrap_or(prev.data.start);
                    let end = prev.data.transform_end.unwrap_or(prev.data.end);
                    let next_from = next.data.transform_start.unwrap_or(next.data.start);
                    // prefix_next = rel(prev.transform_end -> next.transform_start) ·
                    //               rel(prev.transform_start -> prev.transform_end) · prefix_prev
                    next.prefix = axis.relative(end, next_from, anchor)
                        .mul(axis.relative(from, end, anchor))
                        .mul(prev.prefix);
                }
            }
            Ok(Self { events: timed, axis, fallback })
        }

        /// 取 t 时刻的「采样值」与所属事件。取最后一个 start <= t+EPS 的事件；
        /// 瞬时事件直接返回其 start 值，否则按缓动子区间 / 贝塞尔求进度。
        fn sample(&self, time: f64) -> (f64, Option<&TimedEvent>) {
            let n = self.events.partition_point(|e| e.start <= time + EPS);
            if n == 0 { return (self.fallback, None); }
            let entry = &self.events[n - 1];
            let e = &entry.data;
            if e.start == e.end { return (e.start, Some(entry)); }
            let p = ((time - entry.start) / (entry.end - entry.start)).clamp(0., 1.);
            let eased = if e.bezier.get().unwrap_or(false) {
                easing::bezier_y(p, e.bezier_points)
            } else {
                // 只取缓动曲线的 [easing_left, easing_right] 段并重新归一化
                let f = |v: f64| easing::next(e.easing_type, v);
                let base = f(e.easing_left);
                let range = f(e.easing_right) - base;
                if range.abs() < 1e-12 { p }
                else { (f(e.easing_left + (e.easing_right - e.easing_left) * p) - base) / range }
            };
            (e.start + (e.end - e.start) * eased, Some(entry))
        }

        /// 把点从轨道基准值 space 变换到采样值 space：
        /// M = axis.relative(transform_start, sampled, anchor or center) · prefix
        fn transform(&self, point: (f64, f64), sample: (f64, Option<&TimedEvent>),
                     center: Position) -> (f64, f64) {
            match sample.1 {
                Some(e) => {
                    let from = e.data.transform_start.unwrap_or(e.data.start);
                    let anchor = e.data.anchor.unwrap_or(center);
                    self.axis.relative(from, sample.0, anchor).mul(e.prefix).apply(point)
                }
                None => point,
            }
        }
    }

    pub struct Area {
        center: Position,
        half: Position,
        appear: f64,
        disappear: f64,
        intervals: Vec<(f64, f64, f64)>, // start, end, readyFlash 秒
        invert: bool,
        tracks: [Track; 5], // moveX, moveY, rotate, scaleX, scaleY
    }
    impl Area {
        pub fn new(data: AreaData, tempo: &Tempo) -> Result<Self, String> {
            let center = Position {
                x: (data.bottom_left.x + data.top_right.x) / 2.,
                y: (data.bottom_left.y + data.top_right.y) / 2.,
            };
            let half = Position {
                x: (data.top_right.x - data.bottom_left.x).abs() / 2.,
                y: (data.top_right.y - data.bottom_left.y).abs() / 2.,
            };
            if [center.x, center.y, half.x, half.y].iter().any(|v| !v.is_finite()) {
                return Err("invalid rectangle".into());
            }
            let appear = tempo.time(data.appear_time)?;
            let disappear = tempo.time(data.disappear_time)?;
            if appear > disappear { return Err("appearTime after disappearTime".into()); }
            let mut raw = Vec::new();
            for i in data.active_intervals {
                let (a, b) = (tempo.time(i.start_time)?, tempo.time(i.end_time)?);
                if a > b { return Err("invalid active interval".into()); }
                if a < b { raw.push((a, b, i.ready_flash.seconds())); }
            }
            raw.sort_by(|a, b| a.0.total_cmp(&b.0));
            if raw.windows(2).any(|w| w[0].1 > w[1].0) { return Err("overlapping active intervals".into()); }
            // 活动区间裁剪到 appear..disappear 之内
            let intervals = raw.into_iter()
                .map(|(a, b, r)| (a.max(appear), b.min(disappear), r))
                .filter(|(a, b, _)| a < b)
                .collect();
            let mk = |ev: Vec<Event>, axis: Axis, fallback: f64| Track::new(ev, axis, fallback, center, tempo);
            Ok(Self {
                center, half, appear, disappear, intervals, invert: data.is_invert,
                tracks: [
                    mk(data.move_x_events, Axis::Move, center.x)?,
                    mk(data.move_y_events, Axis::Move, center.y)?,
                    mk(data.rotate_events, Axis::Rotate, 0.)?,
                    mk(data.scale_x_events, Axis::X, 1.)?,
                    mk(data.scale_y_events, Axis::Y, 1.)?,
                ],
            })
        }

        /// 采样结果 = (屏幕 OBB, 预警闪烁强度 mix)。
        /// mix 在 Ready 阶段按 cos 做 3 次脉冲：`(1+cos(6π·u))/2`，
        /// Active 为 1，Disabled 为 0。
        pub fn sample(&self, time: f64, mirror: bool, canvas: Rect) -> Option<(Block, f32)> {
            if time + EPS < self.appear || time + EPS >= self.disappear { return None; }
            let n = self.intervals.partition_point(|i| i.0 <= time + EPS);
            let active = n != 0 && time + EPS < self.intervals[n - 1].1;
            let next = self.intervals.get(n);
            let ready = !active && next.is_some_and(|&(a, _, r)| r > 0. && time + EPS >= a - r);
            let mix = if active { 1. }
                else if ready {
                    let &(a, _, r) = next.unwrap();
                    ((1. + (((time - a + r) / r).clamp(0., 1.) * 6. * PI).cos()) / 2.) as f32
                } else { 0. };

            let values = self.tracks.each_ref().map(|tr| tr.sample(time));
            // 先缩放 X/Y，再旋转；最后加平移增量（与官方锚点链等价的分解方式）
            let mut p = (self.center.x, self.center.y);
            for i in [3, 4, 2] {
                p = self.tracks[i].transform(p, values[i], self.center);
            }
            p.0 += values[0].0 - self.center.x;
            p.1 += values[1].0 - self.center.y;

            // 画布单位 -> 屏幕像素，X: [-675,675]、Y: [-450,450] 映射到整块逻辑画布
            let half_x = (self.half.x * values[3].0).abs() / CANVAS_W * canvas.w as f64;
            let half_y = (self.half.y * values[4].0).abs() / CANVAS_H * canvas.h as f64;
            if half_x == 0. || half_y == 0. { return None; }
            let mut center = Vec2::new(
                canvas.x + (p.0 / CANVAS_W + 0.5) as f32 * canvas.w,
                canvas.y + (0.5 - p.1 / CANVAS_H) as f32 * canvas.h,
            );
            let half = Vec2::new(half_x as f32, half_y as f32);
            let mut angle = values[2].0.to_radians() as f32;
            if mirror {
                center.x = 2. * canvas.x + canvas.w - center.x;
                angle = -angle;
            }
            let phase = if active { Phase::Active } else if ready { Phase::Ready } else { Phase::Disabled };
            Some((Block {
                center, half, axis: Vec2::from_angle(angle), angle,
                phase, opacity: 1., subtract: self.invert, next: true,
            }, mix))
        }
    }
}

// ============================================================================
// 6. Field：可见性筛选、反转奇偶判定、触点捕获锁存
// ============================================================================
pub mod field {
    use crate::{block::{Block, Phase}, math::{Rect, Vec2}, official, rpe_next};

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Contact { pub id: u64, pub position: Option<Vec2>, pub pressed: bool }

    #[derive(Default)]
    pub struct Field {
        areas: Vec<official::Area>,
        next: Vec<rpe_next::Area>,
        /// rpe-next 的 ignoreTripleInversion：开启后仅「反转计数恰为 1」算被遮挡
        next_single_inversion: bool,
        /// ends[i] = areas[0..=i] 中最大的 disappear_time（前缀最大值）。
        /// 这样双向 seek 都能用两次二分定位候选区间，无需按时间分桶分配内存。
        ends: Vec<f32>,
        pub visible: Vec<Block>,
        /// 已被噪域吞掉的触点 id 与最后位置
        pub caught: Vec<(u64, Vec2)>,
        /// 当前歌曲时间，供着色器 Params.x 使用
        pub time: f32,
    }
    impl Field {
        pub fn new(areas: Vec<official::Area>, next: Vec<rpe_next::Area>,
                   next_single_inversion: bool) -> Self {
            let mut areas: Vec<_> = areas.into_iter()
                .filter(|a| a.disappear_time > a.appear_time)
                .collect();
            areas.sort_by(|a, b| a.appear_time.total_cmp(&b.appear_time));
            let mut end = f32::NEG_INFINITY;
            let ends = areas.iter_mut().map(|a| {
                a.move_events.sort_by(|x, y| x.time.total_cmp(&y.time));
                a.scale_events.sort_by(|x, y| x.time.total_cmp(&y.time));
                a.rotate_events.sort_by(|x, y| x.time.total_cmp(&y.time));
                end = end.max(a.disappear_time);
                end
            }).collect();
            Self { areas, next, next_single_inversion, ends, ..Default::default() }
        }

        /// 官方：普通块置 true，反转块对每个命中者翻转一次，最后求 XOR。
        fn native_blocked(&self, p: Vec2) -> bool {
            let mut normal = false;
            let mut inverse = false;
            for b in self.visible.iter().filter(|b| !b.next && b.phase == Phase::Active) {
                if b.contains(p) {
                    if b.subtract { inverse = !inverse; } else { normal = true; }
                }
            }
            normal ^ inverse
        }
        /// rpe-next：普通块置 true；反转按次数奇偶，或开启 single 时要求恰为 1。
        fn next_blocked(&self, p: Vec2) -> bool {
            let mut normal = false;
            let mut inverse = 0u32;
            for b in self.visible.iter().filter(|b| b.next && b.phase == Phase::Active) {
                if b.contains(p) {
                    if b.subtract { inverse += 1; } else { normal = true; }
                }
            }
            normal ^ if self.next_single_inversion { inverse == 1 } else { inverse % 2 == 1 }
        }
        pub fn blocked(&self, p: Vec2) -> bool { self.native_blocked(p) || self.next_blocked(p) }

        /// 每帧更新可见几何 + 过滤触点。
        /// 排序键 (subtract, phase) 保证普通块先画、反转块后画，与 XOR 遮罩一致。
        pub fn update(&mut self, t: f32, mirror: bool, canvas: Rect, contacts: &mut Vec<Contact>) {
            if self.areas.is_empty() && self.next.is_empty() { return; }
            self.time = t;
            self.visible.clear();
            if !self.areas.is_empty() {
                let first = self.ends.partition_point(|&end| end <= t);
                let last = self.areas.partition_point(|a| a.appear_time <= t);
                self.visible.extend(self.areas[first..last].iter().filter_map(|a| a.at(t, mirror, canvas)));
            }
            self.visible.extend(self.next.iter().filter_map(|a| a.sample(t as f64, mirror, canvas).map(|(b, _)| b)));
            self.visible.sort_unstable_by_key(|b| (b.subtract, b.phase));

            // 已捕获的触点：只有松手（!pressed 且不再上报）后才释放锁存
            self.caught.retain(|(id, _)| contacts.iter().any(|c| c.position.is_some() && c.id == *id && !c.pressed));
            contacts.retain(|c| {
                let Some(p) = c.position else { return true; }; // 无坐标（键盘等）不拦截
                if let Some((_, prev)) = self.caught.iter_mut().find(|(id, _)| *id == c.id) {
                    *prev = p; // 已吞掉，持续更新位置但不放回
                } else if self.blocked(p) {
                    self.caught.push((c.id, p)); // 首次进入噪域：吞掉
                } else { return true; }
                false
            });
        }
    }

    /// 触点被吞时的附加效果：红色像素簇由歌曲时间 + 触点 id 播种的 LCG 生成，
    /// 锁到歌曲时钟，暂停即冻结；同时上层会据此对音频做低通/闷音（muffle）。
    pub fn touch_sparks(time: f32, contact_id: u64) -> Vec<(Vec2, f32, f32)> {
        let mut seed = (time * 24.) as u32 ^ (contact_id as u32).wrapping_mul(123457);
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.
        };
        let mut out = Vec::with_capacity(102);
        for _ in 0..102 {
            let delta = (Vec2::new(next(), next()) - Vec2::new(0.5, 0.5)) * Vec2::new(244., 192.);
            let alpha = (1. - delta.length() / 125.).clamp(0., 1.) * 0.86;
            let size = 8. * (1. + (next() * 2.6).floor());
            out.push((delta, size, alpha));
        }
        out
    }
}

// ============================================================================
// 7. 着色器算法（原样保留 GLSL，供对照；下面注释给出每步数学含义）
// ============================================================================
pub mod shader {
    /// 顶点着色器：只传 uv 与顶点色（遮罩颜色由 CPU 写入）。
    pub const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model;
uniform mat4 Projection;
varying highp vec2 uv;
varying lowp vec4 tint;
void main(){
    uv=texcoord;
    tint=color0/255.0;
    gl_Position=Projection*Model*vec4(position,1.0);
}"#;

    /// 遮罩相减材质：Equation::Add，src=OneMinusDestinationColor，dst=OneMinusSourceColor。
    /// 对二值/线性遮罩有 dst' = src*(1-dst) + dst*(1-src) = src XOR dst。
    pub const MASK: &str = r#"#version 100
precision mediump float;
varying lowp vec4 tint;
void main(){gl_FragColor=tint;}"#;

    /// 噪域主着色器。变量含义：
    ///   Texture     = 遮罩 RT（R=激活/G=预警/B=禁用）
    ///   BlockNoise1 = 低频块状噪声（双向滚动形成位移场）
    ///   PointNoise  = 火花点状噪声
    ///   TouchNoise  = 触控增亮颗粒（FD_Noise_00000）
    ///   Backdrop    = 本帧已绘制完成内容的整屏快照
    ///   Crop        = 逻辑画布在快照中的 UV 矩形（负高度翻转 GL 上下方向）
    ///   Params      = (歌曲时间, 触控强度 0/1, 1/画布宽, 1/画布高)
    ///
    /// 算法要点：
    ///   a. `mirrored(p)` 把 UV 三角波折叠成无缝平铺，配合 Nearest 采样得到块状像素噪声；
    ///   b. 位移场在斜交基 dir=(1,1)/√2、across=(-1,1)/√2 上取两路滚动噪声，
    ///      flow.xy 是位移向量，flow.z 是局部亮度；
    ///   c. 采样遮罩前先对 p 加 0.1*flow.xy 做扰动（maskUV），使遮罩边缘呈锯齿噪波；
    ///   d. rim() 对遮罩 R 通道取 8 邻域最大外扩差值，得到边界发光；
    ///   e. enabledColor 用 6px 网格量化后的 p+0.15*flow.xy 去采样 Backdrop，
    ///      实现「像素化折射」，再与旋转 HSV 着色 + PointNoise 火花混合；
    ///   f. 触控时按 60 rad/s 旋转采样 TouchNoise，整体亮度乘 1 + strength*(0.65+grain+0.35*sin(43t))；
    ///   g. 预警/禁用层 off=max(G,B) 叠加 backdrop+disabledColor 与脉冲 shine；
    ///   h. 输出由预乘 alpha 转直通 alpha：light/max(alpha,eps)，供 SrcAlpha 混合。
    pub const NOISE_FRAGMENT: &str = r#"#version 100
#ifdef GL_ES
precision highp float;
#endif
varying highp vec2 uv;
uniform sampler2D Texture; // Coverage: enabled, warning, disabled.
uniform sampler2D BlockNoise1;
uniform sampler2D PointNoise;
uniform sampler2D TouchNoise;
uniform sampler2D Backdrop; // snapshot of the completed frame under this overlay
uniform vec4 Crop;
uniform float Dim;
uniform vec4 Params; // song time, touch intensity, inverse canvas size

// The source material animates in bottom-up UVs. All PNGs and the mask
// are uploaded top-down, so convert only at the texture boundaries.
vec2 topDown(vec2 p) {
    return vec2(p.x, 1.0 - p.y);
}
vec2 mirrored(vec2 p) {
    return topDown(1.0 - abs(mod(p, 2.0) - 1.0));
}
float block(vec2 p) {
    return texture2D(BlockNoise1, mirrored(p)).r;
}
vec2 snapToGrid(vec2 p) {
    vec2 cell = 6.0 * Params.zw;
    return (floor(p / cell) + 0.5) * cell;
}

// Two scrolling noise fields form a displacement in a diagonal basis.
// The third component is the local brightness shared by fill and sparks.
const vec2 dir = vec2(0.70710678, 0.70710678);
const vec2 across = vec2(-0.70710678, 0.70710678);
vec3 field(float a, float b) {
    return vec3(dir * (a - 0.5) + across * (b - 0.5), 0.5 * (a + b));
}
float sparks(vec2 p, vec3 flow, float scale) {
    vec2 q = p * vec2(3.0, 1.2) + flow.xy * scale;
    return flow.z * texture2D(PointNoise, topDown(fract(q))).r;
}
vec3 backdrop(vec2 p) {
    return Dim * texture2D(Backdrop, Crop.xy + topDown(clamp(p, 0.0, 1.0)) * Crop.zw).rgb;
}

// Shift the sampled illustration in HSV before overlaying the spark map.
vec3 tintSpark(vec3 c, vec3 spark) {
    if (spark.r == 0.0) return max(2.0 * c - 1.0, 0.0);
    float value = max(max(c.r, c.g), c.b);
    float range = value - min(min(c.r, c.g), c.b);
    float hue = 0.0;
    if (range > 0.00001) {
        if (c.r == value) hue = (c.g - c.b) / range;
        else if (c.g == value) hue = 2.0 + (c.b - c.r) / range;
        else hue = 4.0 + (c.r - c.g) / range;
    }
    hue = hue / 6.0 + 0.2 * spark.r;
    float sat = range / max(value, 0.00001) + 0.2 * spark.g;
    vec3 wheel = abs(fract(hue + vec3(0.0, 0.666667, 0.333333)) * 6.0 - 3.0);
    c = (value + 0.2 * spark.b) * mix(vec3(1.0), clamp(wheel - 1.0, 0.0, 1.0), sat);
    return clamp(mix(2.0 * c * spark, 1.0 - 2.0 * (1.0 - c) * (1.0 - spark),
                     step(vec3(0.5), c)), 0.0, 1.0);
}

vec3 enabledColor(vec2 p, float t) {
    vec2 q = p * vec2(0.8, 0.3);
    vec3 flow = field(block(snapToGrid(q + dir * (1.5 * t))),
                      block(snapToGrid(q + across * (1.5 * t))));
    vec3 color = backdrop(snapToGrid(p) + 0.15 * flow.xy);
    vec3 spark = vec3(1.0, 0.2849, 0.2849) * 5.69 * sparks(p, flow, 2.39);
    vec3 fill = vec3(0.7132, 0.2355, 0.2355) - 0.411 * flow.z;
    return mix(fill, tintSpark(color, spark), 0.667);
}
vec3 disabledColor(vec2 p, float t) {
    vec2 q = p * vec2(0.5, 0.2);
    vec3 flow = field(block(q + dir * (0.3 * t)), block(q + across * (0.3 * t)));
    return vec3(0.497, 0.1377, 0.1377) * 0.4
         + vec3(0.3113, 0.0778, 0.0778) * 3.5 * sparks(p, flow, 2.29);
}

vec2 maskUV(vec2 p, float t) {
    vec2 q = p * vec2(2.13, 1.02);
    vec3 flow = field(block(q + dir * (2.59 * t)), block(q + across * (2.59 * 0.83 * t)));
    return topDown(p + 0.1 * flow.xy);
}
float rim(vec2 q, float center) {
    if (center >= 1.0) return 0.0;
    vec2 d = 3.0 * Params.zw;
    float outer = max(texture2D(Texture, q + vec2(d.x, 0.0)).r,
                      texture2D(Texture, q - vec2(d.x, 0.0)).r);
    outer = max(outer, max(texture2D(Texture, q + vec2(0.0, d.y)).r,
                           texture2D(Texture, q - vec2(0.0, d.y)).r));
    outer = max(outer, max(texture2D(Texture, q + d).r, texture2D(Texture, q - d).r));
    d.y = -d.y;
    outer = max(outer, max(texture2D(Texture, q + d).r, texture2D(Texture, q - d).r));
    return max(outer - center, 0.0);
}

void main() {
    vec2 p = topDown(uv);
    float t = Params.x * 0.05;
    vec2 q = maskUV(p, t);
    vec3 masks = texture2D(Texture, q).rgb;
    float edge = 0.8 * rim(q, masks.r);
    float off = max(masks.g, masks.b);
    if (edge + masks.r + off < 0.0001) discard;

    vec3 light = vec3(1.0, 0.3302, 0.3302) * edge;
    if (masks.r > 0.0) light += masks.r * enabledColor(p, t);
    if (Params.y > 0.0) {
        vec2 offset = vec2(cos(60.0 * Params.x), sin(60.0 * Params.x));
        vec2 samplePos = p * vec2(1.5, 1.46) + 0.03 * Params.x * offset;
        float grain = texture2D(TouchNoise, mirrored(samplePos)).r;
        light *= 1.0 + Params.y * (0.65 + grain + 0.35 * sin(43.0 * Params.x));
    }

    // The source uses additive disabled/ready layers underneath a
    // premultiplied active layer. Emit straight alpha for Macroquad.
    float alpha = 0.667 * masks.r + edge;
    if (off > 0.0) {
        float shine = 0.12 * (1.0 + 0.5 * sin(37.9 * Params.x));
        light += (1.0 - alpha) * (off * (backdrop(p) + disabledColor(p, t))
                                  + masks.g * shine);
        alpha += (1.0 - alpha) * off;
    }
    gl_FragColor = vec4(clamp(light / max(alpha, 0.0001), 0.0, 1.0), alpha);
}"#;
}

// ============================================================================
// 8. 渲染管线：离屏遮罩 -> 整屏快照 -> 折射合成
// ============================================================================
pub mod renderer {
    use crate::{field::Field, math::Rect, shader};

    /// 图形 API 的最小抽象（真实项目里对应 macroquad/miniquad 的 RenderTarget/Material）。
    pub trait Gpu {
        fn set_mask_target(&mut self);
        fn clear_black(&mut self);
        fn use_material(&mut self, material: &str);
        fn use_default_material(&mut self);
        fn draw_rotated_rect(&mut self, cx: f32, cy: f32, w: f32, h: f32, angle: f32,
                             color: (f32, f32, f32, f32));
        fn set_screen_camera(&mut self);
        fn flush(&mut self);
        fn grab_screen(&mut self);
        fn set_uniform(&mut self, name: &str, values: &[f32]);
        fn bind_backdrop(&mut self);
        fn draw_mask_quad(&mut self, dest: Rect);
    }

    /// 镜头：把世界坐标换算到屏幕像素（用于求 Crop）。
    pub trait Camera {
        fn world_to_screen(&self, p: crate::math::Vec2) -> crate::math::Vec2;
    }

    pub struct Renderer {
        pub mask_size: (u32, u32), // 原实现为 800×450，Linear 过滤
        pub noise_enabled: bool,
    }
    impl Default for Renderer {
        fn default() -> Self { Self { mask_size: (800, 450), noise_enabled: true } }
    }
    impl Renderer {
        /// 一帧的噪域后处理。调用前场景（背景、音符、特效、HUD）已经画完。
        pub fn paint(&self, field: &Field, canvas: Rect,
                     screen: (f32, f32), camera: &dyn Camera, gpu: &mut dyn Gpu) {
            // --- Pass 1：绘制 RGB 通道编码的遮罩 ---
            gpu.set_mask_target();
            gpu.clear_black();
            let mut subtracting = false;
            for b in &field.visible {
                // 可见块已按 (subtract, phase) 排序：遇到第一个反转块后启用 XOR 材质
                if b.subtract && !subtracting {
                    gpu.use_material("subtract"); // OneMinusDstColor / OneMinusSrcColor
                    subtracting = true;
                }
                gpu.draw_rotated_rect(b.center.x, b.center.y,
                                      2. * b.half.x, 2. * b.half.y, b.angle,
                                      b.mask_color());
            }
            gpu.use_default_material();
            gpu.set_screen_camera();

            if !self.noise_enabled || screen.0 < 1. || screen.1 < 1. { return; }

            // --- Pass 2：抓取已完成帧作为折射源 ---
            gpu.flush(); // 确保调用方排队的绘制已提交
            gpu.grab_screen();

            // Crop：逻辑画布四角投影到屏幕后归一化；高度取负值，
            // 把 OpenGL 自下而上的 snapshot 转成着色器期望的 top-down UV。
            let a = camera.world_to_screen(canvas.point());
            let b = camera.world_to_screen(crate::math::Vec2::new(canvas.right(), canvas.bottom()));
            let left = a.x.min(b.x) / screen.0;
            let right = a.x.max(b.x) / screen.0;
            let top = a.y.min(b.y) / screen.1;
            let bottom = a.y.max(b.y) / screen.1;
            let crop = [left, 1. - top, right - left, -(bottom - top)];
            // 不 clamp：宽屏/平板布局下 1600×900 安全区可能部分超出镜头，
            // 但必须保留可见片元与屏幕的精确映射。
            let params = [
                field.time,
                if field.caught.is_empty() { 0. } else { 1. },
                1. / canvas.w, 1. / canvas.h,
            ];
            gpu.set_uniform("Crop", &crop);
            gpu.set_uniform("Dim", &[1.0]); // 场景已在绘制时调暗，不重复压暗
            gpu.set_uniform("Params", &params);
            gpu.bind_backdrop();
            gpu.use_material(shader::NOISE_FRAGMENT);
            gpu.draw_mask_quad(canvas); // 全屏 quad：Mask 纹理拉伸到整块画布
            gpu.use_default_material();
        }
    }

    /// 渲染层级（来自 stage.rs）：
    ///   背景/曲绘 -> 判定线与音符 -> 特效 -> HUD -> draw_noise() -> touch_sparks()
    ///   -> 暂停/倒计时控件
    /// 即噪域捕获的是前面所有层的合成结果，但不会折射暂停 UI。
    pub const LAYER_ORDER: &[&str] = &[
        "backdrop/art", "judge lines & notes", "chart fx", "HUD",
        "noise overlay (grab_screen + refraction)", "touch sparks",
        "pause / countdown UI",
    ];
}
