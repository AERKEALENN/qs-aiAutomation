// 发行版使用 windows 子系统（不弹黑色控制台窗口）；调试版保留控制台方便看日志。
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    qsai_desktop_automation_lib::run()
}
