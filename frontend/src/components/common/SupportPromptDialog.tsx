import { Coffee, Heart, MessageSquare } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import {
	Dialog,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogPanel,
	DialogPopup,
	DialogTitle,
} from '@/components/ui/dialog'
import { useTranslation } from '@/i18n'
import { openExternalUrl } from '@/lib/openExternalUrl'
import { IS_STORE_BUILD } from '@/lib/platform'
import { calculateAverageSpeed } from '@/lib/support-prompt'
import { formatTransferSpeed } from '@/lib/transfer-history'
import { formatFileSize } from '@/lib/utils'
import {
	DONATE_LINK,
	GITHUB_SPONSORS_LINK,
	KOFI_LINK,
	PRO_SURVEY_LINK,
} from '@/lib/version'
import { useSupportPromptStore } from '@/store/support-prompt-store'

/**
 * Occasional "support DashBeam" prompt after a fast or large transfer.
 * Opened by the success screen's Done; gating lives in `lib/support-prompt`.
 */
export function SupportPromptDialog() {
	const { t } = useTranslation()
	const transfer = useSupportPromptStore((s) => s.transfer)
	const close = useSupportPromptStore((s) => s.close)
	const markDonateClicked = useSupportPromptStore((s) => s.markDonateClicked)
	const optOut = useSupportPromptStore((s) => s.optOut)

	// Keep the last transfer so the content doesn't blank during the exit
	// animation.
	const [shown, setShown] = useState(transfer)
	if (transfer && transfer !== shown) setShown(transfer)

	const size = shown
		? formatFileSize(shown.fileSize, { precision: 1, smallPrecision: 1 })
		: ''
	const speed = shown
		? formatTransferSpeed(calculateAverageSpeed(shown.fileSize, shown.duration))
		: null

	const donate = (url: string) => {
		markDonateClicked()
		void openExternalUrl(url)
	}

	return (
		<Dialog
			open={transfer !== null}
			onOpenChange={(open) => {
				if (!open) close()
			}}
		>
			<DialogPopup>
				<DialogHeader>
					<DialogTitle>{t('supportPrompt.title')}</DialogTitle>
					<DialogDescription>
						{speed
							? t('supportPrompt.transferStats', { size, speed })
							: t('supportPrompt.transferSize', { size })}{' '}
						{t('supportPrompt.body')}
					</DialogDescription>
				</DialogHeader>
				<DialogPanel className="flex flex-col gap-2">
					{IS_STORE_BUILD ? null : (
						<>
							<Button
								variant="outline"
								onClick={() => donate(GITHUB_SPONSORS_LINK)}
							>
								<Heart className="size-4" />
								{t('supportPrompt.githubSponsors')}
							</Button>
							<Button variant="outline" onClick={() => donate(KOFI_LINK)}>
								<Coffee className="size-4" />
								{t('supportPrompt.kofi')}
							</Button>
							<Button variant="outline" onClick={() => donate(DONATE_LINK)}>
								<Coffee className="size-4" />
								{t('supportPrompt.buyMeACoffee')}
							</Button>
						</>
					)}
					<Button
						variant="ghost"
						onClick={() => {
							close()
							void openExternalUrl(PRO_SURVEY_LINK)
						}}
					>
						<MessageSquare className="size-4" />
						{t('supportPrompt.survey')}
					</Button>
				</DialogPanel>
				<DialogFooter>
					<Button variant="ghost" onClick={optOut}>
						{t('supportPrompt.dontAskAgain')}
					</Button>
					<Button onClick={close}>{t('supportPrompt.maybeLater')}</Button>
				</DialogFooter>
			</DialogPopup>
		</Dialog>
	)
}
