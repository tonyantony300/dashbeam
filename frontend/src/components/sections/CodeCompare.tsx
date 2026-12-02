import { useTranslation } from '@/i18n'

/** A short code shown on both devices to compare, not to type. A dashed code (ABCD-EFGH) shows one box per group. */
export function CodeCompare({ code, hint }: { code: string; hint: string }) {
	const { t } = useTranslation()
	return (
		<section className="flex flex-col items-center gap-3 py-2 text-center">
			<div
				role="img"
				aria-label={t('common:pairing.codeAria', {
					code: code.replace(/-/g, '').split('').join(' '),
				})}
				className="flex gap-1.5 font-semibold text-3xl tabular-nums"
			>
				{(code.includes('-') ? code.split('-') : code.split('')).map((d, i) => (
					<span
						// biome-ignore lint/suspicious/noArrayIndexKey: digits repeat; position is the identity
						key={i}
						className={`grid h-14 min-w-11 place-items-center rounded-2xl bg-muted px-2 ${i === 3 && !code.includes('-') ? 'ml-3' : ''}`}
					>
						{d}
					</span>
				))}
			</div>
			<p className="max-w-xs text-muted-foreground text-sm">{hint}</p>
		</section>
	)
}
