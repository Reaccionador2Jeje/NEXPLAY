use serde::Serialize;
use std::{net::{SocketAddr,TcpStream},process::Command,time::Duration};
#[derive(Serialize)] pub struct StreamingStatus{pub sunshine_detected:bool,pub web_ui_reachable:bool,pub web_ui_address:&'static str}
fn sunshine_available()->bool{
 let native=Command::new("sh").arg("-lc").arg("command -v sunshine >/dev/null 2>&1").status().map(|s|s.success()).unwrap_or(false);
 let flatpak=Command::new("flatpak").args(["info","dev.lizardbyte.sunshine"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s|s.success()).unwrap_or(false);
 native||flatpak
}
pub fn inspect()->StreamingStatus{let addr:SocketAddr="127.0.0.1:47990".parse().unwrap();let reachable=TcpStream::connect_timeout(&addr,Duration::from_millis(250)).is_ok();StreamingStatus{sunshine_detected:sunshine_available(),web_ui_reachable:reachable,web_ui_address:"https://localhost:47990"}}
