const isAndroid = process.env.TAURI_ENV_PLATFORM === 'android'

export default {
	plugins: {
		'@tailwindcss/postcss': {},
		...(isAndroid
			? {
					'postcss-preset-env': {
						browsers: ['chrome 66'],
						stage: 2,
						enableClientSidePolyfills: false,
					},
				}
			: {}),
	},
}
