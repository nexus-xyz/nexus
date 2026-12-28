// The microphone, as far as the system has a say in it (src/main/microphone.ts). The sound itself never goes here: the
// page takes it from the system and gives it to the host process (../speech.ts). A browser asks in its own way.

export interface MicrophoneApi {
  /**
   * The person pressed something that needs the microphone: from here on this page may use it, until `done`. The system
   * asks its own question the first time. False: it said no. `list`: only its names, for the menu, so nothing is asked.
   */
  'app.microphone.ask': { params: { list?: boolean }; result: boolean }
  /** This page needs it no more. */
  'app.microphone.done': { params: void; result: void }
  /** Opens the system's own page for sound, or the one that says which apps may use the microphone. False: nothing opened. */
  'app.microphone.settings': { params: { page: 'sound' | 'privacy' }; result: boolean }
  /** Whether this computer can ask for a fingerprint now. */
  'app.microphone.touchId': { params: void; result: boolean }
  /** Asks for it, for a risky request that the person approved by voice. The words of the question are main's own. */
  'app.microphone.confirm': { params: void; result: boolean }
}
