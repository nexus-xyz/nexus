import { execFileSync } from 'node:child_process'
import { mkdirSync } from 'node:fs'
import { needDesk, pause, runChecks, type Checks } from './lab'
import { pictures } from './scenes'

// `npx tsx dev/desktop/pictures.ts [words]`: pictures of the whole screen, for what the page's own shots cannot show:
// websites, the panel and the pill are windows and views of their own. They go to out/desktop.

needDesk()
mkdirSync('out/desktop', { recursive: true })
const all: Checks = {}
for (const [name, { size = [1280, 820], world, env, scene }] of Object.entries(pictures))
  for (const theme of ['light', 'dark'] as const)
    all[`${name} ${theme}`] = {
      world,
      env,
      run: async (lab) => {
      await lab.app.evaluate(({ BrowserWindow }, [width, height]) => BrowserWindow.getAllWindows()[0]!.setBounds({ x: 0, y: 0, width: width!, height: height! }), size)
      // The window's own buttons take their colour from here.
      await lab.app.evaluate(({ nativeTheme }, theme) => void (nativeTheme.themeSource = theme), theme)
      await lab.page.evaluate((theme) => void (document.documentElement.dataset.theme = theme), theme)
      await scene(lab)
      await pause(700)
      execFileSync('import', ['-window', 'root', '-crop', `${size[0]}x${size[1]}+0+0`, '+repage', `out/desktop/${name}-${theme}.png`])
      },
    }
process.exit((await runChecks(all, process.argv.slice(2))) ? 1 : 0)
