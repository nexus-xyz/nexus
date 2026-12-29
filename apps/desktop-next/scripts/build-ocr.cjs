const { execFileSync } = require('node:child_process')
const { mkdirSync, mkdtempSync, rmSync } = require('node:fs')
const { tmpdir } = require('node:os')
const { join } = require('node:path')

function build(output) {
  const dir = mkdtempSync(join(tmpdir(), 'nexus-ocr-'))
  try {
    const binaries = ['arm64', 'x86_64'].map(arch => {
      const binary = join(dir, arch)
      execFileSync('swiftc', ['-O', '-target', arch + '-apple-macos12', '-module-cache-path', dir, join(__dirname, '../native/ocr/main.swift'), '-o', binary])
      return binary
    })
    mkdirSync(output, { recursive: true })
    execFileSync('lipo', ['-create', ...binaries, '-output', join(output, 'nexus-ocr')])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

exports.default = ({ electronPlatformName }) => {
  if (electronPlatformName === 'darwin' && process.platform === 'darwin' && !process.env.NEXUS_SKIP_OCR) build(join(__dirname, '../resources/bin'))
}
if (require.main === module) build(join(__dirname, '../resources/bin'))
