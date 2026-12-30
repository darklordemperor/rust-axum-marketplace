import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Shield } from 'lucide-react'
import { useState } from 'react'

import { apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { SectionCard } from '../../shared/ui'

interface Props {
  token: string
}

export function AccountSecurityPanel({ token }: Props) {
  const queryClient = useQueryClient()
  const [totpSetup, setTotpSetup] = useState<{ secret: string; current_dev_code: string } | null>(
    null,
  )
  const [totpCode, setTotpCode] = useState('')

  const referrals = useQuery({
    queryKey: queryKeys.account.referrals(token),
    queryFn: () =>
      apiRequest<{
        referral_code: string
        total_referrals: number
        total_earned_cents: number
      }>('/api/v1/referrals/me', { token }),
  })

  const sessions = useQuery({
    queryKey: queryKeys.account.sessions(token),
    queryFn: () =>
      apiRequest<{ id: string; created_at: string; expires_at: string }[]>('/api/v1/auth/sessions', {
        token,
      }),
  })

  const setup2fa = useMutation({
    mutationFn: () =>
      apiRequest<{ secret: string; current_dev_code: string }>('/api/v1/auth/2fa/setup', {
        method: 'POST',
        token,
      }),
    onSuccess: (res) => {
      setTotpSetup(res)
      setTotpCode(res.current_dev_code)
    },
  })

  const verify2fa = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/auth/2fa/verify', {
        method: 'POST',
        token,
        body: JSON.stringify({ code: totpCode.trim() }),
      }),
    onSuccess: () => {
      setTotpSetup(null)
      notifyToast({ title: '2FA Enabled' })
    },
  })

  const revokeSession = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/auth/sessions/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      notifyToast({ title: 'Session Revoked', tone: 'info' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.sessions(token) })
    },
  })

  return (
    <SectionCard
      title={
        <>
          <Shield className="h-4 w-4 text-emerald-400" />
          Referrals &amp; Account Security
        </>
      }
      className="space-y-3 text-xs"
    >
      {referrals.data && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-emerald-800/50 bg-emerald-950/20 p-3">
          <div>
            <p className="font-semibold text-emerald-300">
              Invite Friends &amp; Earn +100 THB Wallet Credit
            </p>
            <p className="text-slate-400">
              Code:{' '}
              <strong className="font-mono text-slate-100">{referrals.data.referral_code}</strong> ·{' '}
              {referrals.data.total_referrals} referral(s)
            </p>
          </div>
          <button
            type="button"
            onClick={() => {
              void navigator.clipboard?.writeText(referrals.data.referral_code)
              notifyToast({ title: 'Referral Code Copied', tone: 'info' })
            }}
            className="rounded-lg bg-emerald-500/20 px-2.5 py-1 font-semibold text-emerald-300"
          >
            Copy Code
          </button>
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => setup2fa.mutate()}
          className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-slate-200 hover:border-emerald-500"
        >
          Setup 2FA (TOTP)
        </button>
        {totpSetup && (
          <>
            <input
              value={totpCode}
              onChange={(e) => setTotpCode(e.target.value)}
              placeholder="6-digit code"
              className="w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 font-mono"
            />
            <button
              type="button"
              onClick={() => verify2fa.mutate()}
              className="rounded bg-emerald-500 px-2.5 py-1 font-semibold text-slate-950"
            >
              Verify
            </button>
          </>
        )}
      </div>

      {sessions.data && sessions.data.length > 0 && (
        <ul className="space-y-1">
          {sessions.data.slice(0, 4).map((s) => (
            <li
              key={s.id}
              className="flex items-center justify-between rounded bg-slate-950/60 px-2.5 py-1.5 font-mono text-[11px]"
            >
              <span className="text-slate-400">Session {s.id.slice(0, 8)}</span>
              <button
                type="button"
                onClick={() => revokeSession.mutate(s.id)}
                className="font-sans text-rose-400 hover:underline"
              >
                Revoke
              </button>
            </li>
          ))}
        </ul>
      )}
    </SectionCard>
  )
}
