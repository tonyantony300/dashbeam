import { Loader2 } from 'lucide-react'
import { useTranslation } from '../../../i18n'
import { useAppSettingStore } from '../../../store/app-setting'
import { useUpdaterStore } from '../../../store/updater-store'
import { Button } from '../../ui/button'
import { ListRow } from '@/components/sections/ListRow'
import { Switch } from '../../ui/switch'
import {
	useCheckForUpdatesMutation,
	useInstallUpdate,
} from '../../../hooks/use-updater'
import { useIsWindowsPortable } from '../../../hooks/use-windows-portable'
import { RestartToUpdate, UpdateError } from '../../common/update-actions'
import { UpdateProgressBar } from '../../common/update-progress'
import { VERSION, VERSION_DISPLAY } from '../../../lib/version'
import { toastManager } from '../../ui/toast'

export function AutoUpdate() {
	const { t, i18n } = useTranslation()
	const value = useAppSettingStore((r) => r.autoUpdate)
	const toggle = useAppSettingStore((r) => r.setAutoUpdate)
	const { data: isPortable = false } = useIsWindowsPortable()

	const phase = useUpdaterStore((s) => s.phase)
	const version = useUpdaterStore((s) => s.version)
	const downloadedBytes = useUpdaterStore((s) => s.downloadedBytes)
	const contentLength = useUpdaterStore((s) => s.contentLength)
	const progressRatio = useUpdaterStore((s) => s.progressRatio)
	const downloadUrl = useUpdaterStore((s) => s.downloadUrl)
	const lastCheckedAt = useUpdaterStore((s) => s.lastCheckedAt)
	const openWhatsNew = useUpdaterStore((s) => s.openWhatsNew)

	const checkForUpdates = useCheckForUpdatesMutation()
	const { install } = useInstallUpdate()

	let lastChecked: string | null = null
	if (lastCheckedAt !== null) {
		const options = { dateStyle: 'medium', timeStyle: 'short' } as const
		try {
			lastChecked = new Date(lastCheckedAt).toLocaleString(
				i18n.language,
				options
			)
		} catch {
			// A locale directory name the runtime doesn't know as a BCP 47 tag.
			lastChecked = new Date(lastCheckedAt).toLocaleString(undefined, options)
		}
	}

	const handleCheckForUpdates = () => {
		checkForUpdates.mutate(undefined, {
			onSuccess: (update) => {
				if (!update) {
					toastManager.add({
						title: t('updater.noUpdatesTitle'),
						description: t('updater.noUpdatesDescription'),
						type: 'info',
					})
				}
			},
		})
	}

	if (isPortable) {
		return (
			<ListRow
				wrap
				title={t('updater.portableTitle')}
				subtitle={t('updater.portableDescription')}
			/>
		)
	}

	return (
		<>
			<ListRow
				wrap
				title={t('settings.general.autoCheckUpdates.label')}
				subtitle={t('settings.general.autoCheckUpdates.description')}
				trailing={
					<Switch
						aria-label={t('settings.general.autoCheckUpdates.label')}
						checked={value}
						onCheckedChange={toggle}
					/>
				}
			/>

			{/* Status lands inline; the update state lives in the store, so this and
			    the banner can never disagree or start two downloads. */}
			{phase !== 'idle' && (
				<li className="flex flex-col gap-3 px-3 py-2">
					<p className="text-muted-foreground text-sm">
						{phase === 'available' &&
							t('updater.newVersionAvailableInline', { version })}
						{phase === 'available' && downloadUrl
							? ` ${t('updater.sideloadHint')}`
							: null}
						{phase === 'downloading' &&
							t('updater.downloadingTitle', { version })}
						{phase === 'installing' && t('updater.installingTitle')}
						{phase === 'ready' && t('updater.readyTitle', { version })}
						{phase === 'restarting' && t('updater.restarting')}
					</p>

					{(phase === 'downloading' || phase === 'installing') && (
						<UpdateProgressBar
							downloadedBytes={downloadedBytes}
							contentLength={phase === 'downloading' ? contentLength : null}
							progressRatio={phase === 'downloading' ? progressRatio : null}
						/>
					)}

					{(phase === 'available' || phase === 'ready') && <UpdateError />}

					{phase === 'available' && (
						<div className="flex items-center justify-end gap-2">
							{version && (
								<Button
									variant="link"
									size="sm"
									className="me-auto px-0"
									onClick={() => openWhatsNew({ version, installed: false })}
								>
									{t('updater.whatsNew')}
								</Button>
							)}
							<Button size="sm" onClick={() => void install()}>
								{downloadUrl ? t('updater.download') : t('updater.updateNow')}
							</Button>
						</div>
					)}

					{phase === 'ready' && <RestartToUpdate />}
				</li>
			)}

			{/* Always offered: auto-check only runs every few hours. */}
			<ListRow
				wrap
				title={t('updater.currentVersion', { version: VERSION_DISPLAY })}
				subtitle={
					lastChecked
						? t('updater.lastChecked', { time: lastChecked })
						: undefined
				}
				trailing={
					<Button
						variant="secondary"
						size="sm"
						onClick={handleCheckForUpdates}
						disabled={
							checkForUpdates.isPending ||
							(phase !== 'idle' && phase !== 'available')
						}
					>
						{checkForUpdates.isPending ? (
							<Loader2 className="size-4 animate-spin" />
						) : null}
						{t('updater.checkForUpdates')}
					</Button>
				}
			>
				<button
					type="button"
					className="mt-0.5 rounded-sm text-muted-foreground text-xs underline underline-offset-2 outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
					onClick={() => openWhatsNew({ version: VERSION, installed: true })}
				>
					{t('updater.whatsNew')}
				</button>
			</ListRow>
		</>
	)
}
