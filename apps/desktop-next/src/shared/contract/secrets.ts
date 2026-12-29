// The secret files that agents hold now (the engine's `host_active_secrets`, version 1 of its protocol). Names and times
// only: a value never comes back.

export interface ActiveSecret {
  id: string
  /** The session that asked, as the engine of its computer knows it. */
  thread: string
  name: string
  /** How long the file stays, from the moment of the answer. */
  ms: number
  /** The engine could not delete the file. It stays until a Revoke works. */
  failed: boolean
}

export interface ActiveSecrets {
  secrets: ActiveSecret[]
  /**
   * Ask again with it, and the answer waits until the list changes. Absent: there is no engine to ask now (its machine
   * is not up, or it has no such list), so ask later.
   */
  seen?: string
}

export interface SecretsApi {
  /** `cloud`: the session runs on a cloud machine, not on this computer. */
  'secrets.active': { params: { session: string; cloud: boolean; seen?: string }; result: ActiveSecrets }
  /** Answers once the engine has deleted the files. */
  'secrets.revoke': { params: { session: string; cloud: boolean; secrets: Pick<ActiveSecret, 'id' | 'thread'>[] }; result: void }
}
