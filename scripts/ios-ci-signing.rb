# Switches the generated Xcode project's release configuration to manual App
# Store signing for the app and share extension targets. Called by
# ios-ci-signing.sh.
#
# Usage: ruby ios-ci-signing.rb <project.xcodeproj> <team id> <app profile uuid> <extension profile uuid>
require 'xcodeproj'

project_path, team, app_profile, extension_profile = ARGV
abort 'usage: ios-ci-signing.rb <project> <team> <app profile> <extension profile>' if extension_profile.nil?

project = Xcodeproj::Project.open(project_path)
signed = []

project.targets.each do |target|
  profile =
    if target.name.end_with?('_iOS') then app_profile
    elsif target.name == 'ShareExtension' then extension_profile
    end
  next unless profile

  target.build_configurations.each do |config|
    next unless config.name.casecmp?('release')

    settings = config.build_settings
    # Drop XcodeGen's preset identities (including [sdk=…] variants) so they
    # cannot override the distribution ones below.
    settings.keys.grep(/\A(CODE_SIGN_IDENTITY|PROVISIONING_PROFILE|DEVELOPMENT_TEAM)/).each do |key|
      settings.delete(key)
    end
    settings['CODE_SIGN_STYLE'] = 'Manual'
    settings['CODE_SIGN_IDENTITY'] = 'Apple Distribution'
    settings['DEVELOPMENT_TEAM'] = team
    settings['PROVISIONING_PROFILE_SPECIFIER'] = profile
    signed << target.name
  end
end

abort "expected the app and ShareExtension release configs, signed: #{signed.inspect}" unless signed.size == 2

project.save
puts "manual signing set for: #{signed.join(', ')}"
