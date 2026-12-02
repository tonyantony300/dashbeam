import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'
import { StatusNotice } from './StatusNotice'

type Action = { label: string; onClick: () => void }

/**
 * Nearby found no one, or can't run here: say why in plain words and offer a
 * way that doesn't need the local network. `blocked` switches from the
 * "no one found" checklist to "this network/device can't do Nearby";
 * `details` is the raw engine reason, kept for support.
 */
export function NearbyFallback({
	blocked,
	details,
	primary,
	secondary,
}: {
	blocked?: string
	details?: string | null
	primary: Action
	secondary?: Action
}) {
	const { t } = useTranslation()
	const reasons = [
		t('common:contacts.add.nearbyReasonWifi'),
		t('common:contacts.add.nearbyReasonOpen'),
		t('common:contacts.add.nearbyReasonVisible'),
		t('common:contacts.add.nearbyReasonNetwork'),
	]
	return (
		<div className="flex flex-col gap-4">
			{blocked ? (
				<StatusNotice tone="warning" title={blocked}>
					<p>{t('common:contacts.add.nearbyFallbackBody')}</p>
					{details && (
						<details className="mt-1">
							<summary className="cursor-pointer">
								{t('common:contacts.add.nearbyDetails')}
							</summary>
							<code className="mt-1 block break-words font-mono text-xs">
								{details}
							</code>
						</details>
					)}
				</StatusNotice>
			) : (
				<section className="flex flex-col gap-2 text-sm">
					<h3 className="font-medium">
						{t('common:contacts.add.nearbyEmptyTitle')}
					</h3>
					<ul className="list-disc space-y-1 ps-5 text-muted-foreground">
						{reasons.map((r) => (
							<li key={r}>{r}</li>
						))}
					</ul>
				</section>
			)}
			<div className="flex flex-col gap-2 *:rounded-full">
				<Button onClick={primary.onClick}>{primary.label}</Button>
				{secondary && (
					<Button variant="ghost" onClick={secondary.onClick}>
						{secondary.label}
					</Button>
				)}
			</div>
		</div>
	)
}
