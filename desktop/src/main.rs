use std::fs::File;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon, WindowBuilder};
use wry::WebViewBuilder;

struct ServerGuard {
    child: Option<Child>,
}

impl ServerGuard {
    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ServerGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

fn pick_port() -> u16 {
    if let Ok(listener) = TcpListener::bind("127.0.0.1:3000") {
        drop(listener);
        return 3000;
    }
    let listener =
        TcpListener::bind("127.0.0.1:0").expect("No se pudo reservar un puerto local en 127.0.0.1");
    listener.local_addr().expect("local_addr").port()
}

fn find_server_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("orbit-creative-server");
            if sibling.is_file() {
                return sibling;
            }
            let sibling_dev = dir.join("server");
            if sibling_dev.is_file() {
                return sibling_dev;
            }
        }
    }
    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let release = manifest_root.join("target/release/server");
    if release.is_file() {
        return release;
    }
    manifest_root.join("target/debug/server")
}

fn find_icon_path() -> Option<PathBuf> {
    if let Ok(dist) = std::env::var("ORBIT_DIST_DIR") {
        let p = PathBuf::from(dist).join("orbit-logo.png");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let share = dir.join("../share/orbit-creative/dist/orbit-logo.png");
            if share.is_file() {
                return Some(share);
            }
            let appdir_icon = dir.join("../../orbit-creative.png");
            if appdir_icon.is_file() {
                return Some(appdir_icon);
            }
        }
    }
    let dev = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("web/public/orbit-logo.png");
    dev.is_file().then_some(dev)
}

fn load_window_icon() -> Option<Icon> {
    let path = find_icon_path()?;
    let file = File::open(path).ok()?;
    let decoder = png::Decoder::new(file);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];

    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => bytes
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        _ => return None,
    };
    Icon::from_rgba(rgba, info.width, info.height).ok()
}

fn wait_for_health(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let addr = format!("127.0.0.1:{port}");
    while Instant::now() < deadline {
        if let Ok(mut stream) = TcpStream::connect(&addr) {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
            let req =
                format!("GET /api/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
            if stream.write_all(req.as_bytes()).is_ok() {
                let mut resp = [0u8; 64];
                if let Ok(n) = stream.read(&mut resp) {
                    if n > 0
                        && std::str::from_utf8(&resp[..n])
                            .unwrap_or("")
                            .contains("200")
                    {
                        return true;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    false
}

fn open_external(url: &str) {
    let _ = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn main() {
    let port = pick_port();
    let server_bin = find_server_binary();
    let url = format!("http://127.0.0.1:{port}");

    let mut cmd = Command::new(&server_bin);
    cmd.env("ORBIT_PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let child = cmd.spawn().unwrap_or_else(|e| {
        panic!(
            "No se pudo lanzar orbit-creative-server ({}): {e}",
            server_bin.display()
        )
    });
    let server = Arc::new(Mutex::new(ServerGuard { child: Some(child) }));

    if !wait_for_health(port, Duration::from_secs(8)) {
        if let Ok(mut guard) = server.lock() {
            guard.stop();
        }
        panic!("El servidor local no respondió en {url}/api/health");
    }

    let event_loop = EventLoop::new();
    let mut builder = WindowBuilder::new()
        .with_title("Orbit Creative")
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(960.0, 640.0));

    if let Some(icon) = load_window_icon() {
        builder = builder.with_window_icon(Some(icon));
    }

    let window = Rc::new(
        builder
            .build(&event_loop)
            .expect("No se pudo crear la ventana de escritorio"),
    );

    let local_origin = url.clone();
    let window_ipc = window.clone();
    let server_ipc = server.clone();
    let webview_builder = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((15, 15, 15, 255))
        .with_new_window_req_handler(move |target_url| {
            if !target_url.starts_with(&local_origin) {
                open_external(&target_url);
                false
            } else {
                true
            }
        })
        .with_ipc_handler(move |req| match req.body().as_str() {
            "window:minimize" => {
                let _ = window_ipc.set_minimized(true);
            }
            "window:toggle-maximize" => {
                let next = !window_ipc.is_maximized();
                let _ = window_ipc.set_maximized(next);
            }
            "window:drag" => {
                let _ = window_ipc.drag_window();
            }
            "window:close" => {
                if let Ok(mut guard) = server_ipc.lock() {
                    guard.stop();
                }
                std::process::exit(0);
            }
            _ => {}
        });

    #[cfg(target_os = "linux")]
    let _webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .expect("No se pudo obtener el contenedor GTK de la ventana");
        webview_builder.build_gtk(vbox)
    }
    .expect("No se pudo inicializar WebKitGTK (wry)");

    #[cfg(not(target_os = "linux"))]
    let _webview = webview_builder
        .build(&window)
        .expect("No se pudo inicializar WebView (wry)");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Ok(mut guard) = server.lock() {
                    guard.stop();
                }
                *control_flow = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                if let Ok(mut guard) = server.lock() {
                    guard.stop();
                }
            }
            _ => {}
        }
    });
}
