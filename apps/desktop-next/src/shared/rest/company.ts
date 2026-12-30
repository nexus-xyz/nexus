import { defineLater } from './api'

export interface CompanyPage {
  public: boolean
  shown: boolean
  title: string
  links: { label: string; url: string }[]
  showActivity: boolean
  showMembers: boolean
  membersCap: 'private' | 'any'
}

declare module './api' {
  interface RestApi {
    'company.page': { params: void; result: CompanyPage | null }
    'company.update': { params: Partial<Omit<CompanyPage, 'shown'>>; result: CompanyPage }
    'company.address': { params: { handle: string }; result: string }
    'company.lock': { params: { setting: string; value: boolean | null }; result: void }
  }
}

export default defineLater<'company'>(
  { 'company.page': true, 'company.update': true, 'company.address': true, 'company.lock': true },
  async () => (await import('./company/calls')).default,
)
