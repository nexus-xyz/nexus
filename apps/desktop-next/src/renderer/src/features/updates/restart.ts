import { failed } from '@/models/notices'
import { call } from '@/services/platform'

/** Main asks first when agents would stop. */
export const restart = () => call('app.desktop.restartToUpdate').catch(failed("Couldn't restart"))

/** Opens the file in the browser. The person installs it. */
export const download = () => call('app.desktop.downloadUpdate').catch(failed("Couldn't open the download"))
