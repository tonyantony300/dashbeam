import {
	DownloadSimpleIcon,
	GearSixIcon,
	PaperPlaneTiltIcon,
} from '@phosphor-icons/react'
import { useNavigate } from 'react-router-dom'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'

export type NavKey = 'send' | 'receive' | 'settings'

const paths: Record<NavKey, string> = {
	send: '/',
	receive: '/receive',
	settings: '/settings',
}

const items = [
	{ key: 'send', Icon: PaperPlaneTiltIcon },
	{ key: 'receive', Icon: DownloadSimpleIcon },
	{ key: 'settings', Icon: GearSixIcon },
] as const

/** Sidebar on wide screens, bottom tab bar on narrow ones. */
export function AppNav({
	active,
	variant = 'sidebar',
	className,
	badge,
}: {
	active: NavKey
	variant?: 'sidebar' | 'bar'
	className?: string
	/** A count dot per tab, e.g. pending incoming offers. Zero or missing shows nothing. */
	badge?: Partial<Record<NavKey, number>>
}) {
	const bar = variant === 'bar'
	const navigate = useNavigate()
	const { t } = useTranslation()
	return (
		<nav
			aria-label={t('common:nav.main')}
			className={cn(
				bar
					? 'flex shrink-0 gap-1 border-t bg-background px-2 pt-1 pb-1'
					: 'w-52 shrink-0 flex-col gap-1 bg-muted/40 p-3',
				className
			)}
		>
			{!bar && <div className="px-3 pt-1 pb-4 font-semibold">DashBeam</div>}
			{items.map(({ key, Icon }) => {
				const label = t(`common:nav.${key}`)
				const count = badge?.[key] ?? 0
				const current = key === active
				return (
					<button
						key={key}
						type="button"
						onClick={() => navigate(paths[key])}
						aria-current={current ? 'page' : undefined}
						className={cn(
							'relative flex items-center text-muted-foreground outline-none transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:text-foreground',
							bar
								? 'min-h-12 flex-1 flex-col justify-center gap-0.5 rounded-xl py-1.5 text-xs aria-[current=page]:font-medium'
								: 'min-h-10 gap-3 rounded-xl px-3 py-2 text-sm aria-[current=page]:bg-accent aria-[current=page]:font-medium'
						)}
					>
						<span className="relative">
							<Icon
								aria-hidden="true"
								className="size-5"
								weight={current ? 'fill' : 'regular'}
							/>
							{count > 0 && (
								<span
									aria-hidden="true"
									className="absolute -top-0.5 -right-1 size-2.5 rounded-full bg-primary ring-2 ring-background"
								/>
							)}
						</span>
						{label}
						{count > 0 && (
							<span className="sr-only">
								{t('common:nav.waiting', { count })}
							</span>
						)}
					</button>
				)
			})}
		</nav>
	)
}
