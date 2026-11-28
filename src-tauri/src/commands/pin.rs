use tauri::ipc::Response;
use tauri::AppHandle;

use crate::services::pin_service;

/// 这张贴图的像素字节（32 位 BMP）。返回**原始字节**（前端拿到 `ArrayBuffer`），不套 JSON：
/// 一张 4K 的图走 JSON 会变成几千万个数字的字符串，编解码都白花时间。
///
/// `async` 是为了**离开主线程**：Tauri 里没标 `async` 的命令在 IPC 那条线程（Windows 上就是
/// 主线程的消息循环）上同步跑完，一张 4K 图拷 32 MB 的这段时间里，柱体与面板都不会重绘。
#[tauri::command(async)]
pub fn pin_image(app: AppHandle, label: String) -> Result<Response, String> {
    pin_service::image(&app, &label).map(Response::new)
}

/// 这张贴图的排版：工具带在图哪一侧、带多高。页面先问这个，再调 `pin_ready`。
///
/// 不标 `async`：一次锁内查询，换成线程池反而多一次调度。
#[tauri::command]
pub fn pin_layout(app: AppHandle, label: String) -> Result<pin_service::PinLayout, String> {
    pin_service::layout(&app, &label)
}

/// 页面画好了：把窗口显示出来。不激活、不抢前台。
#[tauri::command]
pub fn pin_ready(app: AppHandle, label: String) {
    pin_service::show(&app, &label);
}

/// 复制这张图到剪贴板。
///
/// `async`：24 位 DIB 是逐像素重排一遍，全屏截图那一下在主线程上跑会把整机卡住。
#[tauri::command(async)]
pub fn pin_copy(app: AppHandle, label: String) -> Result<(), String> {
    pin_service::copy(&app, &label)
}

/// 存成 PNG（`图片\Prismbar\截屏-<本地时间>.png`），返回路径。
///
/// `async`：编码加落盘要几百毫秒，在主线程上做会堵住别的窗口。
#[tauri::command(async)]
pub fn pin_save(app: AppHandle, label: String) -> Result<String, String> {
    pin_service::save(&app, &label)
}

/// 关掉这张贴图：像素与窗口一起消失。留在主线程——它只碰窗口本身，没有可等的活。
#[tauri::command]
pub fn pin_close(app: AppHandle, label: String) -> Result<(), String> {
    pin_service::close(&app, &label)
}
