import { type ChangeEvent, useState } from 'react'
import { DeviceIcon } from '@/components/sections/DeviceIcon'
import { ListGroup, ListRow } from '@/components/sections/ListRow'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { toastManager } from '@/components/ui/toast'
import { usePairing } from '@/hooks/usePairing'
import { useTranslation } from '@/i18n'
import { formatDeviceTypeLabel } from '@/lib/pairing-api'

/** Settings > This device: the device name other devices see, and a way to rename it. */
export function ThisDeviceSection() {
	const { t } = useTranslation()
	const pairing = usePairing()
	const me = pairing.thisDevice
	const [editing, setEditing] = useState(false)
	const [name, setName] = useState('')

	const save = async () => {
		const next = name.trim()
		if (!next || next === me?.display_name) return setEditing(false)
		try {
			await pairing.renameThisDevice(next)
			setEditing(false)
		} catch {
			toastManager.add({ title: t('common:contacts.failed'), type: 'error' })
		}
	}

	if (editing)
		return (
			<form
				className="flex gap-2"
				onSubmit={(e) => {
					e.preventDefault()
					void save()
				}}
			>
				<Input
					autoFocus
					className="flex-1"
					value={name}
					onChange={(e: ChangeEvent<HTMLInputElement>) =>
						setName(e.target.value)
					}
					aria-label={t('common:settingsScreen.deviceName')}
				/>
				<Button type="submit">{t('common:contacts.save')}</Button>
			</form>
		)

	return (
		<ListGroup>
			<ListRow
				icon={<DeviceIcon type={me?.device_type} />}
				title={me?.display_name ?? '…'}
				subtitle={formatDeviceTypeLabel(me?.device_type)}
				trailing={
					<Button
						size="sm"
						variant="ghost"
						disabled={!me}
						onClick={() => {
							setName(me?.display_name ?? '')
							setEditing(true)
						}}
					>
						{t('common:contacts.editName')}
					</Button>
				}
			/>
		</ListGroup>
	)
}
