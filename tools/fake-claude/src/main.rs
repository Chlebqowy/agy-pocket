// Scripted stand-in for `claude -p --input-format stream-json`: logs argv, then per user
// message emits a sub-agent run, a WebSearch permission request, and a main answer.
use std::io::{BufRead, Write};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let log = std::env::var("FAKE_CLAUDE_LOG").unwrap_or_else(|_| "fake-claude.log".into());
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&log).unwrap();
    writeln!(f, "ARGS {}", args[1..].join(" ")).ok();
    writeln!(f, "ENV USE_BUILTIN_RIPGREP={:?}", std::env::var("USE_BUILTIN_RIPGREP").ok()).ok();
    if args.iter().any(|a| a == "--help") { println!("Usage: claude --permission-prompt-tool --append-system-prompt"); return; }
    let out = std::io::stdout();
    let emit = |s: &str| { let mut o = out.lock(); writeln!(o, "{}", s).unwrap(); o.flush().unwrap(); };
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    while let Some(Ok(line)) = lines.next() {
        writeln!(f, "IN {}", line).ok();
        if !line.contains("\"type\":\"user\"") { continue; }
        emit(r#"{"type":"system","subtype":"init","session_id":"fake-sess","model":"claude-sonnet-5-5"}"#);
        emit(r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_task","name":"Task","input":{"description":"scan the repo","subagent_type":"Explore","prompt":"x"}}]}}"#);
        emit(r#"{"type":"stream_event","parent_tool_use_id":"toolu_task","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"LEAK"}}}"#);
        emit(r#"{"type":"assistant","parent_tool_use_id":"toolu_task","message":{"content":[{"type":"text","text":"sub says hi"},{"type":"tool_use","id":"toolu_g","name":"Grep","input":{"pattern":"TODO","path":"src"}}]}}"#);
        emit(r#"{"type":"user","parent_tool_use_id":"toolu_task","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_g","content":"3 matches"}]}}"#);
        emit(r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"WebSearch","input":{"query":"orbit"}}}"#);
        // wait for the answer to r1
        while let Some(Ok(l)) = lines.next() {
            writeln!(f, "IN {}", l).ok();
            if l.contains("\"r1\"") { break; }
        }
        emit(r#"{"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"toolu_task","content":"done"}]}}"#);
        emit(r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"main answer"}}}"#);
        emit(r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":"main answer"}]}}"#);
        emit(r#"{"type":"result","is_error":false,"usage":{"input_tokens":1,"output_tokens":1}}"#);
    }
}
