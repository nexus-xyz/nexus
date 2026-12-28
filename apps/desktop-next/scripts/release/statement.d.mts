export function statement(version: string, file: string, sha512: string): string
export function sum(path: string, kind: string, as: 'base64' | 'hex'): Promise<string>
export function madeUpKey(): { public: string; secret: string }
export function signWith(secret: string, text: string, comment?: string): string
export function signFile(secret: string, path: string, version: string, said?: string): Promise<string>
