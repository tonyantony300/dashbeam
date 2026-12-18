import { ChevronLeft, ChevronRight, Magnifier } from '@gravity-ui/icons'
import { motion } from 'motion/react'
import { useMemo, useState } from 'react'
import { Link, Outlet, useLocation } from 'react-router-dom'
import { Icon } from '@/components/ds/icon'
import {
	ALL_SECTIONS,
	SETTINGS_GROUPS,
	type SettingsSection,
} from '@/components/settings/settings-sections'
import { useTranslation } from '@/i18n'
import { VERSION_DISPLAY } from '@/lib/version'
import { cn } from '@/lib/utils'
import { RelayChangeGuard } from '../settings/relay'

function useSectionFilter(query: string) {
	const { t } = useTranslation()
	return useMemo(() => {
		const q = query.trim().toLowerCase()
		return SETTINGS_GROUPS.map((group) => ({
			...group,
			items: group.items.filter(
				(item) =>
					!q ||
					t(item.labelKey).toLowerCase().includes(q) ||
					t(item.descKey).toLowerCase().includes(q)
			),
		})).filter((group) => group.items.length > 0)
	}, [query, t])
}

export function currentSection(pathname: string): SettingsSection | undefined {
	const slug = pathname.replace(/^\/settings\/?/, '').split('/')[0]
	return ALL_SECTIONS.find((s) => s.path === slug)
}

/** The section list: SectionNav on desktop, the Settings index on phones. */
export function SettingsNav({ variant }: { variant: 'column' | 'page' }) {
	const { t } = useTranslation()
	const { pathname } = useLocation()
	const [query, setQuery] = useState('')
	const groups = useSectionFilter(query)
	const active = currentSection(pathname)
	return (
		<div className="flex min-h-0 flex-1 flex-col gap-4">
			<label className="flex h-10 items-center gap-2 rounded-md border border-line bg-raised px-3 focus-within:border-foreground focus-within:ring-2 focus-within:ring-foreground-tertiary/20">
				<Icon icon={Magnifier} size="sm" className="text-foreground-tertiary" />
				<input
					value={query}
					onChange={(event) => setQuery(event.target.value)}
					placeholder={t('common:settingsPage.search')}
					aria-label={t('common:settingsPage.search')}
					className="min-w-0 flex-1 bg-transparent text-label font-normal text-foreground outline-none placeholder:text-foreground-tertiary"
				/>
			</label>
			<nav className="flex flex-col">
				{groups.map((group, index) => (
					<div
						key={group.labelKey}
						className={cn(
							'flex flex-col gap-0.5',
							index > 0 && 'mt-3 border-line border-t pt-3'
						)}
					>
						<span className="px-2.5 py-1 text-overline text-foreground-tertiary uppercase">
							{t(group.labelKey)}
						</span>
						{group.items.map((item) => {
							const isActive =
								variant === 'column' && active?.path === item.path
							return (
								<Link
									key={item.path}
									to={`/settings/${item.path}`}
									aria-current={isActive ? 'page' : undefined}
									className={cn(
										'flex items-center gap-2.5 rounded-md px-2.5 text-label outline-none transition-colors duration-150 focus-visible:ring-2 focus-visible:ring-foreground-tertiary/40',
										variant === 'column' ? 'h-9' : 'h-12',
										isActive
											? 'bg-raised text-foreground shadow-pill'
											: 'text-foreground-secondary hover:bg-surface hover:text-foreground'
									)}
								>
									<Icon icon={item.icon} />
									<span className="flex-1 truncate">{t(item.labelKey)}</span>
									{variant === 'page' ? (
										<Icon
											icon={ChevronRight}
											size="sm"
											className="text-foreground-tertiary"
										/>
									) : null}
								</Link>
							)
						})}
					</div>
				))}
				{groups.length === 0 ? (
					<p className="px-2.5 py-2 text-desc text-foreground-tertiary">
						{t('common:settingsPage.noResults')}
					</p>
				) : null}
			</nav>
		</div>
	)
}

/**
 * Settings as a double sidebar (DESIGN.md §6): the app rail, a 240px
 * SectionNav and a centred 600px content column. Phones get the section list
 * as the Settings index and a back link on each section.
 */
export function SettingLayout() {
	const { t } = useTranslation()
	const { pathname, state } = useLocation()
	const section = currentSection(pathname)
	// Opened from elsewhere (Send's "Pair a device"): the back link returns
	// there in one tap instead of going up to the Settings list.
	const back = (state ?? {}) as { backTo?: string; backLabelKey?: string }
	const isIndex = !section && /^\/settings\/?$/.test(pathname)

	return (
		<div className="flex min-h-0 min-w-0 flex-1">
			<aside className="hidden w-[240px] shrink-0 flex-col gap-4 border-line border-e bg-sidebar px-3 pt-5 pb-4 sm:flex">
				<h2 className="px-2.5 text-heading text-foreground">
					{t('common:settings.title')}
				</h2>
				<SettingsNav variant="column" />
				<p className="mt-auto border-line border-t px-2.5 pt-3 text-caption text-foreground-tertiary">
					{t('common:settingsPage.versionLine', { version: VERSION_DISPLAY })}
				</p>
			</aside>
			<main className="min-w-0 flex-1 overflow-y-auto">
				<motion.div
					key={pathname}
					className={cn(
						'mx-auto flex w-full max-w-[600px] flex-col gap-8 px-4 pt-[calc(1rem+var(--safe-area-top))] pb-[calc(3rem+var(--safe-area-bottom))] outline-none sm:px-6 sm:pt-10 lg:px-0'
					)}
					initial={{ opacity: 0 }}
					animate={{ opacity: 1 }}
					transition={{ duration: 0.2, ease: 'easeOut' }}
				>
					{isIndex ? null : (
						<header className="flex flex-col gap-1">
							<Link
								to={back.backTo ?? '/settings'}
								className="-ms-1 mb-2 flex w-fit items-center gap-1 rounded-xs px-1 text-desc font-medium text-foreground-secondary sm:hidden"
							>
								<Icon icon={ChevronLeft} size="sm" />
								{t(back.backLabelKey ?? 'common:settings.title')}
							</Link>
							{section ? (
								<>
									<h1 className="text-title text-foreground">
										{t(section.labelKey)}
									</h1>
									<p className="text-desc text-foreground-secondary">
										{t(section.descKey)}
									</p>
								</>
							) : null}
						</header>
					)}
					<div className="ds-settings flex flex-col gap-8">
						<Outlet />
					</div>
				</motion.div>
			</main>
			<RelayChangeGuard />
		</div>
	)
}
