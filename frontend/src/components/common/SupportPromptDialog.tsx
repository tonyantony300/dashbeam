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
			{/* The beam's heart sits where the close button would; Maybe later closes. */}
			<DialogPopup showCloseButton={false}>
				<DialogHeader className="gap-3">
					<TransferBeam
						size={size}
						speed={speed}
						label={
							speed
								? t('supportPrompt.transferStats', { size, speed })
								: t('supportPrompt.transferSize', { size })
						}
					/>
					<DialogTitle className="pt-3">{t('supportPrompt.title')}</DialogTitle>
					<DialogDescription className="text-pretty">
						{t('supportPrompt.body')}
					</DialogDescription>
				</DialogHeader>
				<DialogPanel className="flex flex-col gap-2">
					{IS_STORE_BUILD ? null : (
						<>
							<Button onClick={() => donate(GITHUB_SPONSORS_LINK)}>
								<Heart className="size-4" />
								{t('supportPrompt.githubSponsors')}
							</Button>
							<div className="flex flex-wrap gap-2">
								<Button
									variant="outline"
									className="flex-1 basis-44"
									onClick={() => donate(KOFI_LINK)}
								>
									<Coffee className="size-4" />
									{t('supportPrompt.kofi')}
								</Button>
								<Button
									variant="outline"
									className="flex-1 basis-44"
									onClick={() => donate(DONATE_LINK)}
								>
									<Coffee className="size-4" />
									{t('supportPrompt.buyMeACoffee')}
								</Button>
							</div>
						</>
					)}
					<Button
						variant="ghost"
						// The label is long enough to need two lines on a phone.
						className="h-auto min-h-9 whitespace-normal py-2 text-muted-foreground"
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
					<Button variant="outline" onClick={close}>
						{t('supportPrompt.maybeLater')}
					</Button>
				</DialogFooter>
			</DialogPopup>
		</Dialog>
	)
}

/**
 * The transfer that just finished, drawn as a beam from this device to a
 * heart, with its size and speed at either end. Fills once on open.
 */
function TransferBeam({
	size,
	speed,
	label,
}: {
	size: string
	speed: string | null
	label: string
}) {
	return (
		<div role="img" aria-label={label} className="flex flex-col gap-2">
			<div className="flex items-center gap-1.5" aria-hidden="true">
				<span className="size-2.5 shrink-0 rounded-full bg-primary" />
				<span className="relative h-0.5 flex-1 overflow-hidden rounded-full bg-border">
					<span className="absolute inset-0 origin-left bg-linear-to-r from-primary/20 to-primary motion-safe:animate-beam-fill" />
				</span>
				<span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground">
					<Heart className="size-4 fill-current" />
				</span>
			</div>
			<div
				className="flex items-baseline justify-between gap-4 tabular-nums"
				aria-hidden="true"
			>
				<span className="font-semibold text-foreground text-lg leading-none">
					{size}
				</span>
				{speed ? (
					<span className="text-muted-foreground text-sm leading-none">
						{speed}
					</span>
				) : null}
			</div>
		</div>
	)
}
