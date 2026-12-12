use softbuffer::{Context, Surface};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[cfg(target_os = "android")]
use winit::platform::android::{activity::AndroidApp, EventLoopBuilderExtAndroid};

// Логическая ширина фиксирована, высота подгоняется под экран.
// Система сама растягивает буфер на весь экран — это бесплатно.
const W: usize = 360;
const MAX_B: usize = 48;
const MAX_E: usize = 48;
const N_STARS: usize = 80;
const DT: f32 = 1.0 / 120.0;

const PW: f32 = 24.0;
const PH: f32 = 18.0;
const EW: f32 = 22.0;

#[derive(Clone, Copy, Default)]
struct Ent {
    x: f32,
    y: f32,
    vy: f32,
    alive: bool,
}

struct Rng(u32);
impl Rng {
    #[inline]
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    #[inline]
    fn f(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
}

struct Game {
    h: usize,
    px: f32,
    cd: f32,
    spawn: f32,
    score: u32,
    dead: bool,
    bullets: [Ent; MAX_B],
    enemies: [Ent; MAX_E],
    stars: [(f32, f32, f32); N_STARS],
    rng: Rng,
}

impl Game {
    fn new(h: usize) -> Self {
        let mut rng = Rng(0x1234_5678);
        let mut stars = [(0.0, 0.0, 0.0); N_STARS];
        for s in stars.iter_mut() {
            *s = (rng.f() * W as f32, rng.f() * h as f32, 20.0 + rng.f() * 100.0);
        }
        Game {
            h,
            px: (W as f32 - PW) / 2.0,
            cd: 0.0,
            spawn: 0.5,
            score: 0,
            dead: false,
            bullets: [Ent::default(); MAX_B],
            enemies: [Ent::default(); MAX_E],
            stars,
            rng,
        }
    }

    #[inline]
    fn py(&self) -> f32 {
        self.h as f32 - 100.0
    }

    fn update(&mut self, target: Option<f32>, dt: f32) {
        let hf = self.h as f32;
        for s in self.stars.iter_mut() {
            s.1 += s.2 * dt;
            if s.1 >= hf {
                s.1 = 0.0;
                s.0 = self.rng.f() * W as f32;
            }
        }
        if self.dead {
            return;
        }

        // Корабль едет за пальцем
        if let Some(tx) = target {
            let goal = tx - PW / 2.0;
            let step = 700.0 * dt;
            self.px += (goal - self.px).clamp(-step, step);
        }
        self.px = self.px.clamp(0.0, W as f32 - PW);

        // Автострельба
        let py = self.py();
        self.cd -= dt;
        if self.cd <= 0.0 {
            if let Some(b) = self.bullets.iter_mut().find(|b| !b.alive) {
                *b = Ent { x: self.px + PW / 2.0 - 1.5, y: py, vy: -500.0, alive: true };
                self.cd = 0.14;
            }
        }

        self.spawn -= dt;
        if self.spawn <= 0.0 {
            if let Some(e) = self.enemies.iter_mut().find(|e| !e.alive) {
                *e = Ent {
                    x: self.rng.f() * (W as f32 - EW),
                    y: -EW,
                    vy: 90.0 + self.rng.f() * 90.0 + self.score as f32 * 2.0,
                    alive: true,
                };
            }
            self.spawn = (0.7 - self.score as f32 * 0.01).max(0.18);
        }

        for b in self.bullets.iter_mut().filter(|b| b.alive) {
            b.y += b.vy * dt;
            if b.y < -10.0 {
                b.alive = false;
            }
        }

        for e in self.enemies.iter_mut().filter(|e| e.alive) {
            e.y += e.vy * dt;
            if e.y > hf {
                e.alive = false;
                continue;
            }
            if e.x < self.px + PW && e.x + EW > self.px && e.y < py + PH && e.y + EW > py {
                self.dead = true;
            }
            for b in self.bullets.iter_mut().filter(|b| b.alive) {
                if b.x < e.x + EW && b.x + 3.0 > e.x && b.y < e.y + EW && b.y + 9.0 > e.y {
                    b.alive = false;
                    e.alive = false;
                    self.score += 1;
                    break;
                }
            }
        }
    }

    fn render(&self, buf: &mut [u32]) {
        let h = self.h;
        buf[..W * h].fill(0x0008_0A18);
        for s in self.stars.iter() {
            let c = 0x40 + (s.2 as u32);
            rect(buf, h, s.0 as i32, s.1 as i32, 2, 2, (c << 16) | (c << 8) | c);
        }
        for b in self.bullets.iter().filter(|b| b.alive) {
            rect(buf, h, b.x as i32, b.y as i32, 3, 9, 0x00FF_E040);
        }
        for e in self.enemies.iter().filter(|e| e.alive) {
            rect(buf, h, e.x as i32, e.y as i32, EW as i32, EW as i32, 0x00E0_3C3C);
            rect(buf, h, e.x as i32 + 5, e.y as i32 + 5, 12, 12, 0x0080_1818);
        }
        let py = self.py() as i32;
        let c = if self.dead { 0x0060_6060 } else { 0x0040_E0FF };
        rect(buf, h, self.px as i32, py, PW as i32, PH as i32, c);
        rect(buf, h, self.px as i32 + 9, py - 7, 6, 7, c);

        if self.dead {
            number(buf, h, 0, h as i32 / 2 - 40, 8, self.score, 0x00FF_FFFF, true);
            rect(buf, h, W as i32 / 2 - 40, h as i32 / 2 + 20, 80, 24, 0x0040_E070);
        } else {
            number(buf, h, 10, 16, 3, self.score, 0x00FF_FFFF, false);
        }
    }
}

#[inline]
fn rect(buf: &mut [u32], h: usize, x: i32, y: i32, w: i32, hh: i32, c: u32) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(W as i32);
    let y1 = (y + hh).min(h as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for yy in y0..y1 {
        let row = yy as usize * W;
        buf[row + x0 as usize..row + x1 as usize].fill(c);
    }
}

// Мини-шрифт 3x5 для цифр
const FONT: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

fn number(buf: &mut [u32], h: usize, x: i32, y: i32, s: i32, n: u32, c: u32, center: bool) {
    let mut d = [0u8; 10];
    let mut len = 0usize;
    let mut v = n;
    loop {
        d[len] = (v % 10) as u8;
        len += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    let x = if center { W as i32 / 2 - (len as i32 * 4 * s - s) / 2 } else { x };
    for i in 0..len {
        let digit = d[len - 1 - i] as usize;
        for (ry, row) in FONT[digit].iter().enumerate() {
            for cx in 0..3i32 {
                if (row >> (2 - cx)) & 1 == 1 {
                    rect(buf, h, x + (i as i32 * 4 + cx) * s, y + ry as i32 * s, s, s, c);
                }
            }
        }
    }
}

struct App {
    window: Option<Rc<Window>>,
    context: Option<Context<Rc<Window>>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    game: Game,
    cur_h: usize,
    touch: Option<f32>,
    last: Instant,
    acc: f32,
}

impl App {
    fn new() -> Self {
        App {
            window: None,
            context: None,
            surface: None,
            game: Game::new(640),
            cur_h: 0,
            touch: None,
            last: Instant::now(),
            acc: 0.0,
        }
    }

    fn frame(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let lh = ((W as f32 * size.height as f32 / size.width as f32).round() as usize).max(100);
        if lh != self.cur_h {
            surface
                .resize(NonZeroU32::new(W as u32).unwrap(), NonZeroU32::new(lh as u32).unwrap())
                .unwrap();
            self.cur_h = lh;
            self.game.h = lh;
        }

        let now = Instant::now();
        self.acc += (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        while self.acc >= DT {
            self.game.update(self.touch, DT);
            self.acc -= DT;
        }

        let mut buf = surface.buffer_mut().unwrap();
        self.game.render(&mut buf);
        buf.present().unwrap();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let window = Rc::new(el.create_window(Window::default_attributes()).unwrap());
            let context = Context::new(window.clone()).unwrap();
            let surface = Surface::new(&context, window.clone()).unwrap();
            self.window = Some(window);
            self.context = Some(context);
            self.surface = Some(surface);
            self.cur_h = 0;
            self.last = Instant::now();
        }
    }

    fn suspended(&mut self, _el: &ActiveEventLoop) {
        self.surface = None;
        self.context = None;
        self.window = None;
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Touch(t) => {
                let Some(window) = &self.window else { return };
                let width = window.inner_size().width.max(1) as f32;
                let lx = t.location.x as f32 / width * W as f32;
                match t.phase {
                    TouchPhase::Started => {
                        if self.game.dead {
                            self.game = Game::new(self.cur_h.max(100));
                        }
                        self.touch = Some(lx);
                    }
                    TouchPhase::Moved => self.touch = Some(lx),
                    TouchPhase::Ended | TouchPhase::Cancelled => self.touch = None,
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: AndroidApp) {
    let event_loop = EventLoop::builder().with_android_app(app).build().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
  }
      
