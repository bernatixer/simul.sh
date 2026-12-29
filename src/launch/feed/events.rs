use super::*;

impl Feed {
    fn question(&mut self, id: &Value, input: &Value) {
        if let (Some(id), Some(text)) = (id.as_str(), input["questions"][0]["question"].as_str()) {
            self.question_id = Some(id.into());
            self.report.notice = Some(Notice::Question(compact(text)));
        }
    }

    fn answered(&mut self, id: &str) {
        if self.question_id.as_deref() == Some(id) {
            self.question_id = None;
            self.report.notice = None;
        }
    }

    pub(super) fn codex_event(&mut self, record: &Value) {
        let p = &record["payload"];
        match p["type"].as_str().unwrap_or_default() {
            "item_completed" if p["item"]["type"] == "SubAgentActivity" => {
                let item = &p["item"];
                let Some(id) = item["agent_thread_id"].as_str() else {
                    return;
                };
                match item["kind"].as_str() {
                    Some("started" | "interacted") => {
                        let name = item["agent_path"].as_str().unwrap_or("Subagent");
                        self.report
                            .agents
                            .insert(id.into(), compact(name.trim_start_matches("/root/")));
                    }
                    Some("completed" | "failed" | "closed" | "interrupted") => {
                        self.report.agents.remove(id);
                    }
                    _ => {}
                }
            }
            "function_call"
                if matches!(
                    p["name"].as_str(),
                    Some("request_user_input" | "request_user_input_async")
                ) =>
            {
                if let Some(args) = p["arguments"]
                    .as_str()
                    .and_then(|s| serde_json::from_str(s).ok())
                {
                    self.question(&p["call_id"], &args);
                }
            }
            "function_call_output" => {
                if let Some(id) = p["call_id"].as_str() {
                    self.answered(id);
                }
            }
            "task_started" | "turn_aborted" | "task_complete" => {
                self.question_id = None;
                self.report.notice = p["last_agent_message"].as_str().and_then(Notice::reply);
            }
            _ => {}
        }
    }

    pub(super) fn claude_event(&mut self, record: &Value) {
        if record["isSidechain"] == true {
            return;
        }
        let message = &record["message"];
        match record["type"].as_str() {
            Some("assistant") => {
                for block in message["content"].as_array().into_iter().flatten() {
                    let input = &block["input"];
                    if block["type"] == "text" && message["stop_reason"] == "end_turn" {
                        self.question_id = None;
                        self.report.notice = block["text"].as_str().and_then(Notice::reply);
                    }
                    let Some(id) = block["id"].as_str() else {
                        continue;
                    };
                    match block["name"].as_str() {
                        Some("AskUserQuestion") => self.question(&block["id"], input),
                        Some("Agent" | "Task") => {
                            let name = compact(input["description"].as_str().unwrap_or("Subagent"));
                            self.report.agents.insert(id.into(), name);
                        }
                        Some("Bash") => {
                            if let Some(name) = input["description"].as_str() {
                                self.shell_names.insert(id.into(), compact(name));
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("queue-operation") if record["operation"] == "enqueue" => {
                if let Some(text) = record["content"].as_str() {
                    self.finish_task(text);
                }
            }
            Some("user") => {
                if let Some(text) = message["content"].as_str()
                    && !self.finish_task(text)
                {
                    self.report.notice = None;
                    self.question_id = None;
                    self.shell_names.clear();
                }
                let result = &record["toolUseResult"];
                for block in message["content"].as_array().into_iter().flatten() {
                    let Some(id) = block["tool_use_id"].as_str() else {
                        continue;
                    };
                    self.answered(id);
                    self.report.agents.remove(id);
                    let name = self.shell_names.remove(id);
                    if let Some(task) = result["backgroundTaskId"].as_str() {
                        self.report.shells.insert(
                            task.into(),
                            name.unwrap_or_else(|| "Background shell".into()),
                        );
                    }
                    if result["isAsync"] == true
                        && let Some(task) = result["agentId"].as_str()
                    {
                        self.report.agents.insert(
                            task.into(),
                            compact(result["description"].as_str().unwrap_or("Subagent")),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn finish_task(&mut self, text: &str) -> bool {
        let Some(body) = text.trim_start().strip_prefix("<task-notification>") else {
            return false;
        };
        if let Some((_, rest)) = body.split_once("<task-id>")
            && let Some((id, _)) = rest.split_once("</task-id>")
        {
            self.report.shells.remove(id);
            self.report.agents.remove(id);
        }
        true
    }
}
