import type { RestApi } from '../rest/api'
import type { AppApi, AppEvents } from './app'
import type { AuthApi, AuthEvents } from './auth'
import type { BotsApi, BotsEvents } from './bots'
import type { CodeApi, CodeEvents } from './code'
import type { HostStateApi, HostStateEvents } from './host'
import type { LatexApi, LatexEvents } from './latex'
import type { LocalApi, LocalEvents } from './local'
import type { PlansApi, PlansEvents } from './plans'
import type { ProjectApi } from './project'
import type { RemoteApi } from './remote'
import type { SecretsApi } from './secrets'

// Everything a window can ask for that the core protocol has no words for. `platform.call/on` in the renderer, the
// host's handlers (src/host/rpc) and main's handlers (src/main/ipc.ts) are typed from these maps.
//
// A new Gateway REST call does not go here: add it to its domain file in src/shared/rest.

/** Everything the host utility process answers. */
export interface HostApi extends HostStateApi, AuthApi, BotsApi, LatexApi, LocalApi, CodeApi, PlansApi, ProjectApi, RemoteApi, SecretsApi, RestApi {}
/** What the host answers by itself, without Gateway's REST API. */
export type OwnMethod = keyof HostStateApi | keyof AuthApi | keyof BotsApi | keyof LatexApi | keyof LocalApi | keyof CodeApi | keyof PlansApi | keyof ProjectApi | keyof RemoteApi | keyof SecretsApi
/** Everything the host pushes to windows. */
export interface HostEvents extends AuthEvents, BotsEvents, LatexEvents, LocalEvents, CodeEvents, PlansEvents, HostStateEvents {}

export interface Api extends HostApi, AppApi {}
export interface Events extends HostEvents, AppEvents {}

export type Method = keyof Api
export type Params<M extends Method> = Api[M]['params']
export type Result<M extends Method> = Api[M]['result']
/** `call('x')` when a method takes no params, `call('x', params)` otherwise. */
export type CallArgs<M extends Method> = Params<M> extends void ? [] : [params: Params<M>]
export type EventName = keyof Events

export type HostMethod = keyof HostApi
export type AppMethod = keyof AppApi
export type HostEventName = keyof HostEvents
export type AppEventName = keyof AppEvents

export const isAppMethod = (method: string): method is AppMethod => method.startsWith('app.')

export type * from './app'
export type * from './auth'
export type * from './bots'
export type * from './code'
export type * from './desktop'
export type * from './film'
export type * from './host'
export type * from './latex'
export type * from './local'
export type * from './plans'
export type * from './project'
export type * from './remote'
export type * from './secrets'
export type * from './web'
