use super::*;
use serde_json::json;
use std::io::Write;

#[test]
fn agent_counts_belong_to_one_conversation_and_survive_idle_turns() {
    let mut a = Feed::default();
    let mut b = Feed::default();
    let event = |id, kind| {
        json!({"payload":{"type":"item_completed","item":{
            "type":"SubAgentActivity","agent_thread_id":id,"kind":kind,"agent_path":"/root/review"
        }}})
    };
    for id in ["one", "two", "one"] {
        a.codex_event(&event(id, "started"));
    }
    b.codex_event(&event("one", "started"));
    a.codex_event(&event("one", "completed"));
    a.codex_event(&json!({"payload":{"type":"task_complete","last_agent_message":"Done."}}));
    assert_eq!(a.report.agents.len(), 1);
    assert_eq!(a.report.agents["two"], "review");
    assert!(a.report.notice.is_none());
    assert!(b.report.agents.contains_key("one"));
    a.codex_event(&event("two", "completed"));
    assert!(a.report.agents.is_empty());
}

#[test]
fn codex_only_clears_the_question_that_was_answered() {
    let mut feed = Feed::default();
    let args = json!({"questions":[{"question":"Use staging?"}]}).to_string();
    feed.codex_event(&json!({"payload":{"type":"function_call","name":"request_user_input","call_id":"ask","arguments":args}}));
    let answer =
        |id| json!({"payload":{"type":"function_call_output","call_id":id,"output":"secret"}});
    feed.codex_event(&answer("other"));
    assert_eq!(feed.report.notice.as_ref().unwrap().text(), "Use staging?");
    feed.codex_event(&answer("ask"));
    assert_eq!(feed.report, Report::default());
}

#[test]
fn claude_distinguishes_a_tool_prompt_from_a_question_at_the_end_of_a_reply() {
    let mut feed = Feed::default();
    feed.claude_event(&json!({"type":"assistant","message":{"content":[
        {"type":"tool_use","id":"ask","name":"AskUserQuestion","input":{"questions":[{"question":"Deploy?"}]}}
    ]}}));
    assert!(feed.has_tool_question());
    feed.claude_event(
        &json!({"type":"assistant","message":{"stop_reason":"end_turn","content":[
            {"type":"text","text":"Run the tests?"}
        ]}}),
    );
    assert!(!feed.has_tool_question());
    assert_eq!(feed.report.notice.unwrap().text(), "Run the tests?");
}

#[test]
fn claude_switches_from_tool_to_background_id_without_double_counting() {
    let mut feed = Feed::default();
    feed.claude_event(&json!({"type":"assistant","message":{"content":[
        {"type":"tool_use","id":"a","name":"Agent","input":{"description":"Review"}},
        {"type":"tool_use","id":"b","name":"Bash","input":{"command":"secret","description":"Dev server"}},
        {"type":"tool_use","id":"c","name":"AskUserQuestion","input":{"questions":[{"question":"Deploy?"}]}}
    ]}}));
    assert_eq!(feed.report.agents.len(), 1);
    assert!(feed.report.shells.is_empty());
    assert_eq!(feed.report.notice.as_ref().unwrap().text(), "Deploy?");
    let result = |id, data| json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id}]},"toolUseResult":data});
    feed.claude_event(&result(
        "a",
        json!({"isAsync":true,"agentId":"review","description":"Review"}),
    ));
    feed.claude_event(&result("b", json!({"backgroundTaskId":"server"})));
    feed.claude_event(&result("c", Value::Null));
    assert_eq!(feed.report.agents.len(), 1);
    assert_eq!(feed.report.shells["server"], "Dev server");
    assert!(feed.report.notice.is_none());
    for id in ["review", "server"] {
        let msg = format!(
            "<task-notification>\n<task-id>{id}</task-id>\n<status>completed</status>\n</task-notification>"
        );
        feed.claude_event(&json!({"type":"queue-operation","operation":"enqueue","content":msg}));
    }
    assert_eq!(feed.report, Report::default());
}

#[test]
fn reads_only_complete_new_records_after_launch() {
    let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let mut file = std::fs::File::create_new(&path).unwrap();
    let mut feed = Feed::new(true, 100.);
    feed.path = Some(path.clone());
    let row = |time| {
        json!({"timestamp":time,"payload":{"type":"task_complete","last_agent_message":"2 retry tests failed"}}).to_string()
    };
    writeln!(file, "{}", row("1970-01-01T00:01:39Z")).unwrap();
    write!(file, "{}", row("1970-01-01T00:01:40Z")).unwrap();
    assert_eq!(feed.poll(), None);
    writeln!(file).unwrap();
    assert!(matches!(
        feed.poll().unwrap().notice,
        Some(Notice::Issue(_))
    ));
    assert_eq!(feed.poll(), None);
    writeln!(file, "invalid").unwrap();
    assert_eq!(feed.poll(), None);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn skip_chatter_and_successful_runs() {
    for s in [
        "Reading the code.",
        "0 tests failed",
        "No tests failed.",
        "All tests passed.",
        "I checked why the build failed.",
    ] {
        assert_eq!(Notice::reply(s), None);
    }
    assert_eq!(
        Notice::reply("I've finished.\n**Run it now?**"),
        Some(Notice::Question("Run it now?".into()))
    );
}
