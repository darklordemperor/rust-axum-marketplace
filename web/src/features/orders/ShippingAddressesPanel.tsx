import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { MapPin, Trash2 } from 'lucide-react'
import { type FormEvent, useState } from 'react'

import { type AddressDto, apiRequest } from '../../lib/api'
import { queryKeys } from '../../lib/queryKeys'
import { notifyToast } from '../../lib/toast'
import { SectionCard } from '../../shared/ui'

interface Props {
  token: string
}

export function ShippingAddressesPanel({ token }: Props) {
  const queryClient = useQueryClient()
  const [label, setLabel] = useState('Home')
  const [recipientName, setRecipientName] = useState('')
  const [phone, setPhone] = useState('')
  const [line1, setLine1] = useState('')
  const [city, setCity] = useState('Bangkok')
  const [postalCode, setPostalCode] = useState('10110')

  const addresses = useQuery({
    queryKey: queryKeys.account.addresses(token),
    queryFn: () => apiRequest<AddressDto[]>('/api/v1/addresses', { token }),
  })

  const addAddress = useMutation({
    mutationFn: () =>
      apiRequest('/api/v1/addresses', {
        method: 'POST',
        token,
        body: JSON.stringify({
          label,
          recipient_name: recipientName,
          phone,
          line1,
          city,
          postal_code: postalCode,
          is_default: (addresses.data?.length ?? 0) === 0,
        }),
      }),
    onSuccess: () => {
      setRecipientName('')
      setPhone('')
      setLine1('')
      notifyToast({ title: 'Shipping Address Saved' })
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.addresses(token) })
    },
    onError: (e: Error) =>
      notifyToast({ title: 'Save Address Failed', subtitle: e.message, tone: 'error' }),
  })

  const deleteAddress = useMutation({
    mutationFn: (id: string) =>
      apiRequest<void>(`/api/v1/addresses/${id}`, { method: 'DELETE', token }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.account.addresses(token) })
    },
  })

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault()
    addAddress.mutate()
  }

  return (
    <SectionCard
      title={
        <>
          <MapPin className="h-4 w-4 text-sky-400" />
          Shipping Addresses ({addresses.data?.length ?? 0})
        </>
      }
      className="space-y-4"
    >
      <ul className="space-y-2 text-xs">
        {addresses.data?.map((addr) => (
          <li
            key={addr.id}
            className="flex items-start justify-between rounded-lg border border-slate-800 bg-slate-950/60 p-3"
          >
            <div>
              <p className="font-semibold text-slate-100">
                {addr.label} {addr.is_default ? '· Default' : ''}
              </p>
              <p className="text-slate-300">
                {addr.recipient_name} ({addr.phone})
              </p>
              <p className="text-slate-400">
                {addr.line1}, {addr.city} {addr.postal_code}
              </p>
            </div>
            <button
              type="button"
              onClick={() => deleteAddress.mutate(addr.id)}
              className="text-slate-500 hover:text-rose-400"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </li>
        ))}
      </ul>

      <form onSubmit={handleSubmit} className="space-y-2 border-t border-slate-800 pt-3">
        <p className="text-xs font-medium text-slate-400">Add Shipping Address</p>
        <div className="grid grid-cols-2 gap-2">
          <input
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            placeholder="Label"
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
          />
          <input
            value={phone}
            onChange={(e) => setPhone(e.target.value)}
            placeholder="Phone"
            required
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
          />
        </div>
        <input
          value={recipientName}
          onChange={(e) => setRecipientName(e.target.value)}
          placeholder="Recipient full name"
          required
          className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
        />
        <input
          value={line1}
          onChange={(e) => setLine1(e.target.value)}
          placeholder="Street address"
          required
          className="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
        />
        <div className="grid grid-cols-2 gap-2">
          <input
            value={city}
            onChange={(e) => setCity(e.target.value)}
            placeholder="City"
            required
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
          />
          <input
            value={postalCode}
            onChange={(e) => setPostalCode(e.target.value)}
            placeholder="Postal code"
            required
            className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs"
          />
        </div>
        <button
          type="submit"
          disabled={addAddress.isPending}
          className="w-full rounded-lg bg-sky-500 py-1.5 text-xs font-semibold text-slate-950 hover:bg-sky-400"
        >
          Save Address
        </button>
      </form>
    </SectionCard>
  )
}
