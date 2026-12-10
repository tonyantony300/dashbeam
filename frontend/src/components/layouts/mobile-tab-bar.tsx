import { Link, useLocation } from 'react-router-dom'
import { Icon } from '@/components/ds/icon'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'
import {
	isNavActive,
	PRIMARY_NAV,
	SETTINGS_NAV,
	useIncomingCount,
} from './nav-items'

/** Mobile bottom navigation that replaces the rail under 640px. */
export function MobileTabBar({ className }: { className?: string }) {
	const { t } = useTranslation()
	const { pathname } = useLocation()
	const incoming = useIncomingCount()
	const items = [...PRIMARY_NAV, SETTINGS_NAV]
	return (
		<nav
			aria-label="Main"
			className={cn(
				'flex shrink-0 items-stretch justify-around border-line border-t bg-sidebar px-2 pt-2',
				className
			)}
			style={{ paddingBottom: 'calc(0.5rem + var(--safe-area-bottom))' }}
		>
			{items.map((item) => {
				const active = isNavActive(item, pathname)
				const count = item.key === 'receive' ? incoming : 0
				return (
					<Link
						key={item.key}
						to={item.to}
						aria-current={active ? 'page' : undefined}
						className={cn(
							'flex min-w-16 flex-col items-center gap-1 text-caption outline-none',
							active ? 'text-foreground' : 'text-foreground-tertiary'
						)}
					>
						<span
							className={cn(
								'relative flex h-8 w-[54px] items-center justify-center rounded-full',
								active && 'bg-raised shadow-pill'
							)}
						>
							<Icon icon={item.icon} />
							{count ? (
								<span className="absolute -top-1 right-2.5 h-4 min-w-4 rounded-full bg-info px-1 text-center font-semibold text-[10px] text-primary-foreground leading-4 tabular-nums ring-2 ring-sidebar">
									{count}
								</span>
							) : null}
						</span>
						{t(item.labelKey)}
					</Link>
				)
			})}
		</nav>
	)
}
