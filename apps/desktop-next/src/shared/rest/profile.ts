import { defineLater } from './api'

export interface Profile {
  public: boolean
  shown: boolean
  title: string
  links: { label: string; url: string }[]
  showActivity: boolean
  photoUrl: string
}

declare module './api' {
  interface RestApi {
    'profile.read': { params: void; result: Profile | null }
    'profile.update': { params: Partial<Pick<Profile, 'public' | 'links' | 'showActivity'>> & { title?: string | null; photoUrl?: null }; result: Profile }
    'profile.handle': { params: { handle: string }; result: void }
    'profile.photo': { params: { data: string }; result: Profile }
  }
}

export default defineLater<'profile'>({ 'profile.read': true, 'profile.update': true, 'profile.handle': true, 'profile.photo': true }, async () => (await import('./profile/calls')).default)
