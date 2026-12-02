import { CopyIcon } from '@phosphor-icons/react'
import QRCode from 'react-qr-code'
import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'

/** A link + QR for someone who isn't paired. */
export function ShareLink({
	url,
	note,
	onCopy,
}: {
	url: string
	note?: string
	onCopy?: () => void
}) {
	const { t } = useTranslation()
	return (
		<section className="flex flex-col items-center gap-4 rounded-3xl bg-muted/60 p-5">
			<div className="rounded-lg bg-white p-3">
				<QRCode value={url} size={148} />
			</div>
			<div className="flex w-full items-center gap-2 rounded-full bg-background py-1 pr-1 pl-4">
				<span className="min-w-0 flex-1 truncate font-mono text-xs">{url}</span>
				<Button size="sm" variant="outline" onClick={onCopy}>
					<CopyIcon />
					{t('common:sendScreen.copy')}
				</Button>
			</div>
			{note && (
				<p className="text-center text-muted-foreground text-xs">{note}</p>
			)}
		</section>
	)
}
