import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Bell, CheckCheck } from 'lucide-react'

import { CardListSkeleton } from '../../components/Skeleton'
import { type NotificationDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { EmptyState, SectionCard } from '../../shared/ui'

interface Props {
  token: string | null
}

export function NotificationInboxPanel({ token }: Props) {
  const queryClient = useQueryClient()

  const notifications = useQuery({
    queryKey: queryKeys.infra.notifications(token),
    queryFn: () => apiRequest<NotificationDto[]>('/api/v1/notifications', { token }),
    enabled: Boolean(token),
    refetchInterval: 5000,
  })

  const markAllRead = useMutation({
    mutationFn: () => apiRequest('/api/v1/notifications/read-all', { method: 'POST', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.infra.notifications(token) })
    },
  })

  return (
    <SectionCard
      title={
        <>
          <Bell className="h-4 w-4 text-amber-400" />
          Notification Inbox ({notifications.data?.length ?? 0})
        </>
      }
      action={
        token && (
          <button
            type="button"
            onClick={() => markAllRead.mutate()}
            className="inline-flex items-center gap-1 text-xs text-sky-400 hover:underline"
          >
            <CheckCheck className="h-3.5 w-3.5" />
            Mark all read
          </button>
        )
      }
    >
      {!token ? (
        <EmptyState message="Sign in to view notifications triggered by Kafka/Outbox events." />
      ) : notifications.isLoading ? (
        <CardListSkeleton rows={3} />
      ) : !notifications.data?.length ? (
        <EmptyState message="No notifications yet." />
      ) : (
        <ul className="space-y-2 text-xs">
          {notifications.data.map((n) => (
            <li
              key={n.id}
              className={`rounded-lg border p-3 ${
                n.is_read
                  ? 'border-slate-800 bg-slate-950/40 text-slate-400'
                  : 'border-amber-500/40 bg-amber-500/10 text-slate-100'
              }`}
            >
              <p className="font-semibold">{n.title}</p>
              <p className="mt-0.5 text-slate-300">{n.body}</p>
            </li>
          ))}
        </ul>
      )}
    </SectionCard>
  )
}
