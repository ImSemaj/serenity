import { type FormEvent, useState } from 'react'
import type { Account } from '../../../shared/types'

export function SignIn({ onSignedIn }: { onSignedIn: (account: Account) => void }) {
  const [problem, setProblem] = useState('')
  const [working, setWorking] = useState(false)

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    setWorking(true)
    setProblem('')
    const result = await window.serenity.signIn(String(form.get('server')), String(form.get('user')), String(form.get('password')))
    setWorking(false)
    if (result.ok) onSignedIn(result.value)
    else setProblem(result.message)
  }

  return (
    <>
      <div className="grab-top" />
      <main className="sign-in">
        <h1>Serenity</h1>
        <p>Sign in to your Jellyfin server.</p>
        <form onSubmit={submit}>
          <label>
            Server address
            <input name="server" placeholder="192.168.1.10:8096" autoFocus spellCheck={false} />
          </label>
          <label>
            Username
            <input name="user" autoComplete="username" spellCheck={false} />
          </label>
          <label>
            Password
            <input name="password" type="password" autoComplete="current-password" />
          </label>
          <button className="solid" disabled={working}>{working ? 'Signing in…' : 'Sign in'}</button>
          {problem && <p role="alert">{problem}</p>}
        </form>
      </main>
    </>
  )
}
