import { useState } from 'react'
import { Button } from '@/components/ui/button'
import {
	Dialog,
	DialogFooter,
	DialogHeader,
	DialogPanel,
	DialogPopup,
	DialogTitle,
} from '@/components/ui/dialog'
import { useInstallUpdate } from '@/hooks/use-updater'
import { useTranslation } from '@/i18n'
import { BUNDLED_RELEASE_NOTES } from '@/lib/bundled-changelog'
import { openExternalUrl } from '@/lib/openExternalUrl'
import { notesForVersion, releasePageUrl } from '@/lib/release-notes'
import { VERSION } from '@/lib/version'
import { useUpdaterStore } from '@/store/updater-store'
import { ReleaseNotesView } from './release-notes-view'

/**
 * Release notes for one version, opened from the store: before updating (with
 * an "Update now" button) and once after, on the first launch of the new
 * version. Mounted once, by `AppUpdater`.
 */
export function WhatsNewDialog() {
	const { t } = useTranslation()
	const target = useUpdaterStore((s) => s.whatsNew)
	const close = useUpdaterStore((s) => s.closeWhatsNew)
	const phase = useUpdaterStore((s) => s.phase)
	const pendingVersion = useUpdaterStore((s) => s.version)
	const manifestNotes = useUpdaterStore((s) => s.notes)
	const downloadUrl = useUpdaterStore((s) => s.downloadUrl)
	const { install } = useInstallUpdate()

	// Keep the last target so the content doesn't blank during the exit
	// animation.
	const [shown, setShown] = useState(target)
	if (target && target !== shown) setShown(target)

	const version = shown?.version ?? ''
	// The installed version's notes ship with the app; a pending update's came
	// with the update check. Neither needs the network.
	const markdown = notesForVersion(version, {
		currentVersion: VERSION,
		bundled: BUNDLED_RELEASE_NOTES,
		pendingVersion,
		manifestNotes,
	})
	const canUpdate =
		shown !== null &&
		!shown.installed &&
		phase === 'available' &&
		shown.version === pendingVersion

	return (
		<Dialog
			open={target !== null}
			onOpenChange={(open) => {
				if (!open) close()
			}}
		>
			<DialogPopup>
				<DialogHeader>
					<DialogTitle>{t('updater.whatsNewTitle', { version })}</DialogTitle>
				</DialogHeader>
				<DialogPanel>
					{markdown ? (
						<ReleaseNotesView markdown={markdown} />
					) : (
						<p className="text-muted-foreground text-sm">
							{t('updater.whatsNewUnavailable')}
						</p>
					)}
				</DialogPanel>
				<DialogFooter>
					<Button
						variant="outline"
						onClick={() => void openExternalUrl(releasePageUrl(version))}
					>
						{t('updater.viewOnGithub')}
					</Button>
					{canUpdate ? (
						<Button
							onClick={() => {
								close()
								void install()
							}}
						>
							{downloadUrl ? t('updater.download') : t('updater.updateNow')}
						</Button>
					) : (
						<Button onClick={close}>{t('updater.close')}</Button>
					)}
				</DialogFooter>
			</DialogPopup>
		</Dialog>
	)
}
