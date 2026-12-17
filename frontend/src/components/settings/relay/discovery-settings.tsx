import {
	useCallback,
	useEffect,
	useRef,
	useState,
	type ChangeEvent,
} from 'react'
import { invoke } from '@/lib/platform-api'
import { AlertCircle, Check, Loader2, Minus, Plus } from 'lucide-react'
import { useTranslation } from '../../../i18n'
import { handleExternalLinkClick } from '../../../lib/openExternalUrl'
import { IS_WEB } from '../../../lib/platform'
import { useAppSettingStore } from '../../../store/app-setting'
import { DISCOVERY_DOCS_LINK } from '../../../lib/version'
import {
	DISCOVERY_URL_INVALID_MESSAGE_KEY,
	DNS_ORIGIN_INVALID_MESSAGE_KEY,
	MAX_DISCOVERY_URL_LENGTH,
	MAX_DNS_ORIGIN_LENGTH,
	MAX_NOSTR_RELAY_URL_LENGTH,
	MAX_NOSTR_RELAYS,
	NOSTR_RELAY_INVALID_MESSAGE_KEY,
	isValidDiscoveryUrl,
	isValidDnsOrigin,
	isValidNostrRelayUrl,
	sameRelayUrl,
} from '../../../lib/discovery-url-validation'
import {
	DEFAULT_NOSTR_RELAYS,
	type DiscoveryMode,
	type VerifyDiscoveryResponse,
} from '../../../lib/discovery'
import { relayDraftToCommit } from '../../../lib/nostr-relay-settings'
import { cn } from '../../../lib/utils'
import { Button } from '../../ui/button'
import {
	Frame,
	FrameDescription,
	FrameFooter,
	FramePanel,
	FrameTitle,
} from '../../ui/frame'
import { Input } from '../../ui/input'
import { Label } from '../../ui/label'
import { RadioGroup, RadioGroupItem } from '../../ui/radio-group'
import { toastManager } from '../../ui/toast'

function isDisallowedUrlChar(char: string): boolean {
	const code = char.charCodeAt(0)
	if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) {
		return true
	}
	return /\s/u.test(char)
}

function sanitizeUrlInput(value: string): string {
	const sanitized: string[] = []
	for (const char of value) {
		if (isDisallowedUrlChar(char)) continue
		sanitized.push(char)
		if (sanitized.length >= MAX_DISCOVERY_URL_LENGTH) break
	}
	return sanitized.join('')
}

function sanitizeDnsOriginInput(value: string): string {
	const sanitized: string[] = []
	for (const char of value) {
		if (isDisallowedUrlChar(char)) continue
		sanitized.push(char)
		if (sanitized.length >= MAX_DNS_ORIGIN_LENGTH) break
	}
	return sanitized.join('')
}

function sanitizeRelayUrlInput(value: string): string {
	const sanitized: string[] = []
	for (const char of value) {
		if (isDisallowedUrlChar(char)) continue
		sanitized.push(char)
		if (sanitized.length >= MAX_NOSTR_RELAY_URL_LENGTH) break
	}
	return sanitized.join('')
}

type RelayProbeState = 'idle' | 'ok' | 'failed'

// Self-hosted and Nostr discovery are only wired up on native platforms for
// v1; browsers always use the default discovery.
export function DiscoverySettings() {
	const { t } = useTranslation()
	const discoveryMode = useAppSettingStore((s) => s.discoveryMode)
	const pkarrRelayUrl = useAppSettingStore((s) => s.pkarrRelayUrl)
	const dnsOrigin = useAppSettingStore((s) => s.dnsOrigin)
	const nostrRelays = useAppSettingStore((s) => s.nostrRelays)
	const setDiscoveryMode = useAppSettingStore((s) => s.setDiscoveryMode)
	const setPkarrRelayUrl = useAppSettingStore((s) => s.setPkarrRelayUrl)
	const setDnsOrigin = useAppSettingStore((s) => s.setDnsOrigin)
	const setNostrRelays = useAppSettingStore((s) => s.setNostrRelays)

	// Raw editor rows, including blank placeholders and incomplete values. Only a
	// complete, valid list is committed to the store, so clearing the last relay
	// stays local instead of persisting `['']` and falling back to public relays.
	const [relayDraft, setRelayDraft] = useState<string[]>(() =>
		nostrRelays.length > 0 ? [...nostrRelays] : ['']
	)

	const [verifyStatus, setVerifyStatus] = useState<'idle' | 'ok' | 'failed'>(
		'idle'
	)
	const [verifyResult, setVerifyResult] =
		useState<VerifyDiscoveryResponse | null>(null)

	// The probe that currently owns the busy state, or `null`. Generation alone
	// cannot release it: a probe invalidated mid-flight would leave "Test
	// connection" disabled, and a late release could clear a newer probe's
	// spinner.
	const [activeProbe, setActiveProbe] = useState(0)
	// Bumped whenever the form changes underneath a probe. A probe that finishes
	// after that must not paint its result onto a different configuration: switching
	// mode mid-test used to leave a "verified" tick on a URL nobody tested.
	const probeGeneration = useRef(0)
	const nextProbeId = useRef(0)
	// Last store value this editor wrote or observed, so hydration/external
	// changes refresh the draft without discarding blank rows on our own commit.
	const lastCommittedRelaysRef = useRef(nostrRelays)
	const invalidateProbe = useCallback(() => {
		probeGeneration.current += 1
		setVerifyStatus('idle')
		setVerifyResult(null)
		setActiveProbe(0)
	}, [])
	useEffect(() => {
		if (lastCommittedRelaysRef.current === nostrRelays) return
		lastCommittedRelaysRef.current = nostrRelays
		setRelayDraft(nostrRelays.length > 0 ? [...nostrRelays] : [''])
		invalidateProbe()
	}, [nostrRelays, invalidateProbe])
	const releaseProbe = (probe: number) => {
		setActiveProbe((owner) => (owner === probe ? 0 : owner))
	}
	const isTesting = activeProbe !== 0
	if (IS_WEB) return null

	const trimmed = pkarrRelayUrl.trim()
	const trimmedOrigin = dnsOrigin.trim()
	const isValidFormat = trimmed.length > 0 && isValidDiscoveryUrl(trimmed)
	const isInvalidFormat = trimmed.length > 0 && !isValidFormat
	const isOriginInvalid =
		trimmedOrigin.length > 0 && !isValidDnsOrigin(trimmedOrigin)

	const meaningfulRelays = relayDraft.filter((url) => url.trim().length > 0)
	const isRelayListEmpty = meaningfulRelays.length === 0
	const hasInvalidRelay = meaningfulRelays.some(
		(url) => !isValidNostrRelayUrl(url)
	)
	const relayResults = verifyResult?.relays ?? []
	// The probe reports URLs as the engine serializes them (lowercase host, no
	// default port), so match on the canonical form rather than the spelling.
	const relayResultFor = (url: string) =>
		relayResults.find((result) => sameRelayUrl(result.url, url))
	const relayStateFor = (url: string): RelayProbeState => {
		const match = relayResultFor(url)
		if (!match) return 'idle'
		return match.ok ? 'ok' : 'failed'
	}

	const commitRelayDraft = (next: string[]) => {
		const committed = relayDraftToCommit(next)
		if (committed === null) return
		lastCommittedRelaysRef.current = committed
		setNostrRelays(committed)
	}

	const updateRelayDraft = (next: string[]) => {
		setRelayDraft(next)
		commitRelayDraft(next)
		invalidateProbe()
	}

	const handleModeChange = (value: string) => {
		const next = value as DiscoveryMode
		if (next === 'nostr') {
			if (nostrRelays.some((url) => url.trim().length > 0)) {
				// Re-entering the mode shows the applied list again, dropping an
				// abandoned incomplete draft.
				setRelayDraft([...nostrRelays])
			} else if (relayDraft.every((url) => url.trim().length === 0)) {
				// Seed the editable defaults on first pick; an empty list would make
				// the mode look broken.
				const seeded = [...DEFAULT_NOSTR_RELAYS]
				setRelayDraft(seeded)
				commitRelayDraft(seeded)
			}
		}
		setDiscoveryMode(next)
		invalidateProbe()
	}

	const updateRelayAt = (index: number, value: string) => {
		const next = [...relayDraft]
		next[index] = sanitizeRelayUrlInput(value)
		updateRelayDraft(next)
	}

	const removeRelayAt = (index: number) => {
		const next = relayDraft.filter((_, i) => i !== index)
		updateRelayDraft(next.length > 0 ? next : [''])
	}

	const addRelayRow = () => {
		if (relayDraft.length >= MAX_NOSTR_RELAYS) return
		setRelayDraft([...relayDraft, ''])
	}

	const updateUrl = (value: string) => {
		setPkarrRelayUrl(sanitizeUrlInput(value))
		invalidateProbe()
	}

	const updateDnsOrigin = (value: string) => {
		setDnsOrigin(sanitizeDnsOriginInput(value))
		invalidateProbe()
	}

	const handleTestConnection = async () => {
		if (discoveryMode === 'nostr') {
			await testNostrDiscovery()
			return
		}
		if (!isValidFormat || isOriginInvalid) {
			toastManager.add({
				title: t('settings.network.discovery.verifyFailed'),
				description: isOriginInvalid
					? t(DNS_ORIGIN_INVALID_MESSAGE_KEY)
					: t(DISCOVERY_URL_INVALID_MESSAGE_KEY),
				type: 'error',
			})
			return
		}

		nextProbeId.current += 1
		const probe = nextProbeId.current
		setActiveProbe(probe)
		const generation = probeGeneration.current
		setVerifyStatus('idle')
		setVerifyResult(null)
		try {
			const result = await invoke<VerifyDiscoveryResponse>('verify_discovery', {
				discovery: {
					mode: 'custom',
					pkarr_relay_url: trimmed,
					dns_origin: trimmedOrigin.length > 0 ? trimmedOrigin : null,
				},
			})
			// Only apply this result if the form has not changed since the probe began.
			if (generation !== probeGeneration.current) return
			setVerifyStatus('ok')
			setVerifyResult(result)
			toastManager.add({
				title: t('settings.network.discovery.verifySuccess'),
				description: result.url
					? t('settings.network.discovery.verifySuccessDesc', {
							url: result.url,
							latency: result.latencyMs,
						})
					: t('settings.network.discovery.verifySuccessDescGeneric'),
				type: 'success',
			})
		} catch (error) {
			// Only apply this result if the form has not changed since the probe began.
			if (generation !== probeGeneration.current) return
			setVerifyStatus('failed')
			toastManager.add({
				title: t('settings.network.discovery.verifyFailed'),
				description: String(error),
				type: 'error',
			})
		} finally {
			// Release the busy state only if this probe still owns it: a form
			// change already released it, and a newer probe must keep its spinner.
			releaseProbe(probe)
		}
	}

	async function testNostrDiscovery() {
		if (isRelayListEmpty || hasInvalidRelay) {
			toastManager.add({
				title: t('settings.network.discovery.verifyFailed'),
				description: isRelayListEmpty
					? t('settings.network.discovery.nostrNoRelaysHint')
					: t(NOSTR_RELAY_INVALID_MESSAGE_KEY),
				type: 'error',
			})
			return
		}

		nextProbeId.current += 1
		const probe = nextProbeId.current
		setActiveProbe(probe)
		const generation = probeGeneration.current
		setVerifyStatus('idle')
		setVerifyResult(null)
		try {
			const result = await invoke<VerifyDiscoveryResponse>('verify_discovery', {
				discovery: {
					mode: 'nostr',
					pkarr_relay_url: null,
					dns_origin: null,
					nostr_relays: meaningfulRelays.map((url) => url.trim()),
				},
			})
			const healthy = result.relays?.filter((r) => r.ok).length ?? 0
			const total = result.relays?.length ?? meaningfulRelays.length
			// Only apply this result if the form has not changed since the probe began.
			if (generation !== probeGeneration.current) return
			setVerifyStatus('ok')
			setVerifyResult(result)
			toastManager.add({
				title: t('settings.network.discovery.verifySuccess'),
				description: t('settings.network.discovery.nostrVerifySuccessDesc', {
					healthy,
					total,
					latency: result.latencyMs,
				}),
				type: healthy === total ? 'success' : 'error',
			})
		} catch (error) {
			// Only apply this result if the form has not changed since the probe began.
			if (generation !== probeGeneration.current) return
			setVerifyStatus('failed')
			toastManager.add({
				title: t('settings.network.discovery.verifyFailed'),
				description: String(error),
				type: 'error',
			})
		} finally {
			// Same ownership rule as the custom probe: a form change released
			// the spinner already, and a newer probe keeps its own.
			releaseProbe(probe)
		}
	}

	const canTest =
		discoveryMode === 'nostr'
			? !isTesting && !isRelayListEmpty && !hasInvalidRelay
			: !isTesting && discoveryMode === 'custom' && !isOriginInvalid

	return (
		<Frame>
			<FramePanel className="flex flex-col gap-6">
				<div className="space-y-2">
					<FrameTitle>{t('settings.network.discovery.title')}</FrameTitle>
					<FrameDescription>
						{t('settings.network.discovery.description')}
					</FrameDescription>
				</div>

				<RadioGroup value={discoveryMode} onValueChange={handleModeChange}>
					<button
						type="button"
						onClick={() => handleModeChange('default')}
						className="flex cursor-pointer items-start gap-3 text-left"
					>
						<RadioGroupItem value="default" className="mt-0.5" />
						<div>
							<div className="text-sm font-medium">
								{t('settings.network.discovery.modeDefault')}
							</div>
							<div className="text-sm text-muted-foreground">
								{t('settings.network.discovery.modeDefaultDesc')}
							</div>
						</div>
					</button>

					<button
						type="button"
						onClick={() => handleModeChange('custom')}
						className="flex cursor-pointer items-start gap-3 text-left"
					>
						<RadioGroupItem value="custom" className="mt-0.5" />
						<div>
							<div className="text-sm font-medium">
								{t('settings.network.discovery.modeCustom')}
							</div>
							<div className="text-sm text-muted-foreground">
								{t('settings.network.discovery.modeCustomDesc')}{' '}
								<a
									href={DISCOVERY_DOCS_LINK}
									onClick={(event) =>
										handleExternalLinkClick(event, DISCOVERY_DOCS_LINK)
									}
									target="_blank"
									rel="noopener noreferrer"
									className="underline hover:text-foreground"
								>
									{t('settings.network.discovery.docsLink')}
								</a>
							</div>
						</div>
					</button>

					<button
						type="button"
						onClick={() => handleModeChange('nostr')}
						className="flex cursor-pointer items-start gap-3 text-left"
					>
						<RadioGroupItem value="nostr" className="mt-0.5" />
						<div>
							<div className="text-sm font-medium">
								{t('settings.network.discovery.modeNostr')}
							</div>
							<div className="text-sm text-muted-foreground">
								{t('settings.network.discovery.modeNostrDesc')}
							</div>
						</div>
					</button>
				</RadioGroup>

				{discoveryMode === 'custom' && (
					<div className="space-y-4 rounded-lg border border-border p-4">
						<div className="space-y-2">
							<Label>{t('settings.network.discovery.urlLabel')}</Label>
							<FrameDescription>
								{t('settings.network.discovery.urlDescription')}
							</FrameDescription>
						</div>

						<div className="space-y-1">
							<div className="relative">
								<Input
									value={pkarrRelayUrl}
									onChange={(e: ChangeEvent<HTMLInputElement>) =>
										updateUrl(e.target.value)
									}
									placeholder="https://dns.example.com/pkarr"
									aria-invalid={isInvalidFormat || verifyStatus === 'failed'}
									inputMode="url"
									maxLength={2048}
									className="pr-8"
								/>
								{verifyStatus === 'ok' && (
									<Check
										className="pointer-events-none absolute top-1/2 right-2.5 h-4 w-4 -translate-y-1/2 text-emerald-500"
										aria-label={t('settings.network.discovery.urlVerified')}
									/>
								)}
								{(verifyStatus === 'failed' ||
									(isInvalidFormat && verifyStatus !== 'ok')) && (
									<AlertCircle
										className="pointer-events-none absolute top-1/2 right-2.5 h-4 w-4 -translate-y-1/2 text-destructive"
										aria-hidden="true"
									/>
								)}
							</div>
							{isInvalidFormat && (
								<p className="pl-1 text-xs text-destructive">
									{t(DISCOVERY_URL_INVALID_MESSAGE_KEY)}
								</p>
							)}
						</div>

						<div className="space-y-2">
							<Label>{t('settings.network.discovery.dnsOriginLabel')}</Label>
							<FrameDescription>
								{t('settings.network.discovery.dnsOriginDescription')}
							</FrameDescription>
						</div>

						<div className="space-y-1">
							<Input
								value={dnsOrigin}
								onChange={(e: ChangeEvent<HTMLInputElement>) =>
									updateDnsOrigin(e.target.value)
								}
								placeholder="example.com"
								aria-invalid={isOriginInvalid}
								maxLength={MAX_DNS_ORIGIN_LENGTH}
							/>
							{isOriginInvalid && (
								<p className="pl-1 text-xs text-destructive">
									{t(DNS_ORIGIN_INVALID_MESSAGE_KEY)}
								</p>
							)}
						</div>

						<FrameDescription>
							{t('settings.network.discovery.privacyNote')}
						</FrameDescription>
					</div>
				)}

				{discoveryMode === 'nostr' && (
					<div className="space-y-4 rounded-lg border border-border p-4">
						<div className="space-y-2">
							<Label>{t('settings.network.discovery.nostrRelaysLabel')}</Label>
							<FrameDescription>
								{t('settings.network.discovery.nostrRelaysDescription')}
							</FrameDescription>
						</div>

						<div className="space-y-2">
							{relayDraft.map((relayUrl, index) => {
								const relayTrimmed = relayUrl.trim()
								const relayInvalid =
									relayTrimmed.length > 0 &&
									!isValidNostrRelayUrl(relayTrimmed)
								const probeState = relayStateFor(relayTrimmed)
								const probeError = relayResultFor(relayTrimmed)?.error
								const rowId = `nostr-relay-${index}`
								return (
									<div key={rowId} className="space-y-1">
										<div className="flex items-center gap-2">
											<div className="relative flex-1">
												<Input
													value={relayUrl}
													onChange={(e: ChangeEvent<HTMLInputElement>) =>
														updateRelayAt(index, e.target.value)
													}
													placeholder="wss://relay.example.com"
													aria-label={t(
														'settings.network.discovery.nostrRelayLabel',
														{ index: index + 1 }
													)}
													aria-invalid={
														relayInvalid || probeState === 'failed'
													}
													inputMode="url"
													maxLength={MAX_NOSTR_RELAY_URL_LENGTH}
													className="pr-8"
												/>
												{probeState === 'ok' && (
													<Check
														className="pointer-events-none absolute top-1/2 right-2.5 h-4 w-4 -translate-y-1/2 text-emerald-500"
														aria-label={t(
															'settings.network.discovery.urlVerified'
														)}
													/>
												)}
												{(probeState === 'failed' ||
													(relayInvalid && probeState !== 'ok')) && (
													<AlertCircle
														className="pointer-events-none absolute top-1/2 right-2.5 h-4 w-4 -translate-y-1/2 text-destructive"
														aria-hidden="true"
													/>
												)}
											</div>
											<Button
												variant="ghost"
												size="icon"
												onClick={() => removeRelayAt(index)}
												disabled={
													isTesting || relayDraft.length <= 1
												}
												aria-label={t(
													'settings.network.discovery.nostrRemoveRelay'
												)}
											>
												<Minus className="h-4 w-4" />
											</Button>
										</div>
										{relayInvalid && (
											<p className="pl-1 text-xs text-destructive">
												{t(NOSTR_RELAY_INVALID_MESSAGE_KEY)}
											</p>
										)}
										{!relayInvalid && probeError && (
											<p className="pl-1 text-xs text-destructive">
												{probeError}
											</p>
										)}
									</div>
								)
							})}
						</div>

						<Button
							variant="ghost"
							size="sm"
							onClick={addRelayRow}
							disabled={
								isTesting || relayDraft.length >= MAX_NOSTR_RELAYS
							}
						>
							<Plus className="mr-2 h-4 w-4" />
							{t('settings.network.discovery.nostrAddRelay')}
						</Button>

						<FrameDescription>
							{t('settings.network.discovery.nostrPrivacyNote')}
						</FrameDescription>
					</div>
				)}
			</FramePanel>

			<FrameFooter className="flex-row justify-end">
				<Button
					variant="secondary"
					onClick={handleTestConnection}
					disabled={!canTest}
					className={cn(!canTest && 'opacity-50')}
				>
					{isTesting ? <Loader2 className="mr-2 h-4 w-4 animate-spin" /> : null}
					{t('settings.network.discovery.testConnection')}
				</Button>
			</FrameFooter>
		</Frame>
	)
}
