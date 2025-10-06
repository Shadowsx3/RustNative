use std::ffi::c_void;
use std::sync::Once;
use std::thread;

use actix_web::{get, post, web, App, HttpResponse, HttpServer, Responder, middleware::Logger, HttpRequest};
use jni::objects::JClass;
use jni::sys::{jint, jstring};
use jni::{JNIEnv, JNIVersion, JavaVM};

use android_logger::{Config};
use log::{error, info, LevelFilter};

// ---------- logging & one-time boot ----------
static START_SERVER_ONCE: Once = Once::new();

fn init_android_logger() {
    android_logger::init_once(
        Config::default().with_max_level(LevelFilter::Trace),
    );
}

// ---------- handlers ----------
#[get("/{friend}")] // <- define path parameters
async fn index(req: HttpRequest) -> impl Responder {
    let name: String = req.match_info().get("friend").unwrap().parse().unwrap();
    HttpResponse::Ok().body(format!("Welcome {}!", name))
}

#[post("/echo")]
async fn echo(req_body: String) -> impl Responder {
    info!("POST /echo called");
    HttpResponse::Ok().body(req_body)
}

async fn manual_hello() -> impl Responder {
    info!("GET /hey (manual_hello) called");
    HttpResponse::Ok().body("Hey there!")
}


#[unsafe(no_mangle)]
pub unsafe extern "system" fn JNI_OnLoad(vm: JavaVM, _: *mut c_void) -> jint {
    init_android_logger();

    // Just to prove JNI is alive; also confirms the version we’ll return.
    match vm.get_env() {
        Ok(env) => {
            let v = env.get_version().unwrap_or(JNIVersion::V6);
            info!("JNI_OnLoad: acquired JNIEnv, version={:?}", v);
        }
        Err(e) => {
            error!("JNI_OnLoad: cannot get JNIEnv: {:?}", e);
        }
    }

    // Start Actix exactly once, in a dedicated thread (non-blocking for the JVM).
    START_SERVER_ONCE.call_once(|| {
        thread::spawn(|| {
            init_android_logger();
            info!("Starting Actix Web server on 0.0.0.0:8080…");

            // Run Actix/Tokio runtime on this thread.
            // Disable signal handling (not meaningful on Android).
            let server = HttpServer::new(|| {
                App::new()
                    .wrap(Logger::default())
                    .service(index)
                    .service(echo)
                    .route("/hey", web::get().to(manual_hello))
            })
                .disable_signals()
                .bind(("0.0.0.0", 8080));

            let server = match server {
                Ok(s) => s,
                Err(e) => {
                    error!("Failed to bind Actix server: {}", e);
                    return;
                }
            };

            actix_web::rt::System::new().block_on(async move {
                if let Err(e) = server.run().await {
                    error!("Actix server error: {}", e);
                }
            });
        });
    });

    // Tell the VM which JNI version we support.
    JNIVersion::V6.into()
}

// Java_com_<pkg with underscores>_<Class>_<method>
// com.bassmd.nativeapp -> com_bassmd_nativeapp
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bassmd_nativeapp_MainActivity_getStringFromRust(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    init_android_logger();
    info!("JNI call: MainActivity.getStringFromRust()");
    env.new_string("Hello from Rust")
        .expect("Couldn't create java string!")
        .into_raw()
}
