import { type FormEvent, type ReactNode, useState } from 'react'
import type { Result } from '../../../shared/types'

export const Group = ({ title, children }: { title: string; children: ReactNode }) => (
  <section aria-label={title}>
    <h2>{title}</h2>
    {children}
  </section>
)

export const Option = ({ label, help, stacked, children }: { label: string; help?: string; stacked?: boolean; children?: ReactNode }) => (
  <div className={stacked ? 'option stacked' : 'option'}>
    <div>{label}{help && <small>{help}</small>}</div>
    {children && <div className="controls">{children}</div>}
  </div>
)

export const Switch = ({ label, on, onFlip }: { label: string; on: boolean; onFlip: (on: boolean) => void }) => (
  <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => onFlip(!on)}><span /></button>
)

export function Choice<Value extends string>({ options, value, onChoose }: { options: Record<Value, string>; value: Value; onChoose: (value: Value) => void }) {
  return (Object.keys(options) as Value[]).map((each) => <button key={each} className={each === value ? 'solid' : 'soft'} aria-pressed={each === value} onClick={() => onChoose(each)}>{options[each]}</button>)
}

/** A box for a code from another site. It's hidden as you type, and never kept on this page. */
export function CodeBox({ label, help, onSave }: { label: string; help: string; onSave: (code: string) => Promise<Result<unknown>> }) {
  const [code, setCode] = useState('')
  const [checking, setChecking] = useState(false)
  const [problem, setProblem] = useState('')

  async function save(event: FormEvent) {
    event.preventDefault()
    setChecking(true)
    setProblem('')
    const result = await onSave(code)
    setChecking(false)
    if (result.ok) setCode('')
    else setProblem(result.message)
  }

  return (
    <Option stacked label={label} help={help}>
      <form className="code" onSubmit={(event) => void save(event)}>
        <input type="password" aria-label={label} autoFocus spellCheck={false} value={code} onChange={(event) => setCode(event.target.value)} />
        <button className="solid" disabled={checking}>{checking ? 'Checking…' : 'Save'}</button>
      </form>
      {problem && <p role="alert">{problem}</p>}
    </Option>
  )
}
