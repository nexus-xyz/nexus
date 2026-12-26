// The errors the fake server answers: an object with type, code and message, as both real servers send.
import type { JsonObject } from "./conformance";

const ERROR_TYPES: Record<string, string> = {
  protocol_unsupported: "invalid_request_error",
  seq_ahead: "invalid_request_error",
  subscription_limit: "rate_limit_error",
  prompt_not_open: "invalid_request_error",
  name_taken: "invalid_request_error",
  other_gateway: "invalid_request_error",
  turn_not_found: "not_found",
  invalid_token: "authentication_error",
  unknown_call: "invalid_request_error",
  invalid_request: "invalid_request_error",
  session_not_found: "not_found",
  session_deleted: "not_found",
  access_revoked: "permission_error",
  computer_offline: "invalid_request_error",
  idempotency_key_required: "invalid_request_error",
  idempotency_key_reused: "invalid_request_error",
  session_started: "invalid_request_error",
  path_outside_session: "invalid_request_error",
  path_protected: "invalid_request_error",
  path_private: "permission_error",
  file_not_found: "not_found",
  file_changed: "invalid_request_error",
  file_too_large: "invalid_request_error",
  diff_too_large: "invalid_request_error",
  git_failed: "invalid_request_error",
  pull_request_not_found: "not_found",
  pull_request_changed: "invalid_request_error",
  merge_blocked: "invalid_request_error",
  code_host_failed: "invalid_request_error",
  draft_failed: "server_error",
  other_app_running: "invalid_request_error",
  watch_elsewhere: "invalid_request_error",
  terminal_not_found: "not_found",
  terminal_limit: "rate_limit_error",
  terminal_wrong_state: "invalid_request_error",
  owner_only: "permission_error",
  feature_required: "permission_error",
  start_refused: "invalid_request_error",
  sign_in_running: "invalid_request_error",
  sign_in_not_open: "invalid_request_error",
  no_reset_left: "invalid_request_error",
  install_running: "invalid_request_error",
  install_not_running: "invalid_request_error",
  password_needed: "permission_error",
  client_scope: "permission_error",
  custom_agent_not_found: "not_found",
  custom_agent_exists: "invalid_request_error",
  review_changed: "invalid_request_error",
  confirmation_required: "permission_error",
  shared_memory_off: "invalid_request_error",
  note_not_found: "not_found",
  note_changed: "invalid_request_error",
};

export type Answer = { ok: JsonObject } | { error: JsonObject };

export class Refusal {
  constructor(
    readonly code: string,
    readonly message: string,
    readonly param?: string,
    readonly nexus?: JsonObject,
  ) {}

  static answer(run: () => JsonObject): Answer {
    try {
      return { ok: run() };
    } catch (error) {
      if (error instanceof Refusal) return { error: error.object() };
      throw error;
    }
  }

  object(): JsonObject {
    const error: JsonObject = { type: ERROR_TYPES[this.code] ?? "server_error", code: this.code, message: this.message };
    if (this.param) error.param = this.param;
    if (this.nexus) error.nexus = this.nexus;
    return error;
  }
}
