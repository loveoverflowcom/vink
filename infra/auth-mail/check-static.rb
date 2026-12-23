# Read only: inspect source manifests and proxy policy, without Compose, secrets, DNS or delivery.
require 'yaml'
require 'pathname'

root = Pathname.new(__dir__).parent.parent
def check(condition, message)
  abort(message) unless condition
end

def manifest(file)
  YAML.safe_load_file(file)
end

mail_mount = '/run/vink-resend:ro'
proxy = 'http://vink-resend-egress:3128'
realms = { 'production' => 'prod', 'test' => 'test' }
realms.each do |realm, stub|
  prefix = 'VINK_' + stub.upcase
  base = manifest(root / "infra/#{realm}/compose.yaml")
  overlay = manifest(root / "infra/#{realm}/auth-resend.compose.yaml")
  base_services = base.fetch('services')
  services = overlay.fetch('services')
  check(services.keys.sort == (stub == 'test' ? %w[app identity postgres] : %w[app identity]), "#{realm}: auth overlay changes unrelated services")
  check(base_services['app']['environment']['VINK_AUTH_SIGN_IN'] == 'disabled', "#{realm}: base gate open")
  check(base_services['worker']['environment']['VINK_AUTH_SIGN_IN'] == 'disabled', "#{realm}: worker gate open")
  check(base_services['identity']['volumes'].none? { |v| v.end_with?(mail_mount) }, "#{realm}: key in base")
  google = manifest(root / "infra/#{realm}/auth-google.compose.yaml")
  [base, overlay].each do |file|
    check(!file.to_s.match?(/VINK_\w*GOOGLE|\/run\/vink-google/),
          "#{realm}: Google settings must be opt-in")
  end
  # The fourth file must not change networks, mail, sign-in or expose a credential to any peer.
  required = ->(key, hint) { "${#{prefix}_GOOGLE_#{key}:?#{hint} required}" }
  expected = {
    'app' => { 'environment' => { 'VINK_AUTH_GOOGLE' => "${#{prefix}_AUTH_GOOGLE:-disabled}" } },
    'identity' => {
      'environment' => {
        'VINK_IDENTITY_GOOGLE_REALM' => stub,
        'VINK_IDENTITY_GOOGLE_CLIENT_ID' => required.call('CLIENT_ID', 'Web client'),
        'VINK_IDENTITY_GOOGLE_REDIRECT_URI' => required.call('REDIRECT_URI', 'registered Product callback'),
        'VINK_IDENTITY_GOOGLE_PROXY' => 'http://vink-google-egress:3128',
        'VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE' => '/run/vink-google/client.json'
      },
      'volumes' => [{ 'type' => 'bind', 'source' => required.call('SECRETS_DIR', 'dedicated Google directory'),
                      'target' => '/run/vink-google', 'read_only' => true, 'bind' => { 'create_host_path' => false } }]
    }
  }
  check(google == { 'services' => expected }, "#{realm}: Google overlay, realm or private mount changed")
  app = services.fetch('app')
  identity = services.fetch('identity')
  check(app['environment']['VINK_AUTH_SIGN_IN'] == "\${#{prefix}_AUTH_SIGN_IN:-disabled}", "#{realm}: gate not isolated/fail closed")
  check(app.dig('depends_on', 'identity', 'condition') == 'service_healthy', "#{realm}: startup skips Identity readiness")
  check(!identity.key?('ports') && !base_services['identity'].key?('ports'), "#{realm}: Identity publishes a port")
  check(!base_services['postgres'].key?('ports'), "#{realm}: DB publishes a port")
  private_db = stub == 'test' ? 'auth-test-db' : 'default'
  check(identity['networks'].keys.sort == ['auth-mail', private_db], "#{realm}: Identity must not join an uplink")
  check(identity.dig('networks', 'auth-mail', 'ipv4_address').start_with?("\${#{prefix}_AUTH_MAIL_IDENTITY_IP:?"),
        "#{realm}: Identity has no required realm-specific IP for the proxy ACL")
  check(identity['volumes'].size == 1 && identity['volumes'][0].start_with?("\${#{prefix}_RESEND_SECRETS_DIR:?") &&
        identity['volumes'][0].end_with?(mail_mount), "#{realm}: Identity secret not an isolated read-only bind")
  env = identity.fetch('environment')
  check(env['VINK_IDENTITY_AUTHORITY'] == 'native' && env['VINK_IDENTITY_MAIL_TRANSPORT'] == 'resend-api' &&
        env['VINK_IDENTITY_RESEND_API_KEY_FILE'] == '/run/vink-resend/api-key' && env['VINK_IDENTITY_RESEND_PROXY'] == proxy &&
        env['VINK_IDENTITY_RESEND_FROM'].start_with?("\${#{prefix}_RESEND_FROM:?"),
        "#{realm}: missing required authority/mail prerequisites")
  check(overlay.dig('networks', 'auth-mail') == { 'name' => "vink-#{stub}-auth-mail", 'external' => true },
        "#{realm}: mail isolation is not realm-specific")
  if stub == 'test'
    check(!overlay['networks'].key?('default') && overlay.dig('networks', private_db) == { 'internal' => true } &&
          !app.key?('networks') && !app.key?('ports') &&
          services['postgres'] == { 'networks' => { 'default' => {}, private_db => { 'aliases' => ['postgres'] } } } &&
          !app['environment'].key?('VINK_PUBLIC_ORIGIN') &&
          base_services['app']['environment']['VINK_PUBLIC_ORIGIN'] == '${VINK_PUBLIC_ORIGIN:?}' &&
          base_services['app']['ports'].all? { |p| p.start_with?('127.0.0.1:') }, 'test: default bridge/loopback or private DB isolation changed')
  end
end

{
  'resend' => ['squid.conf.example', 'api.resend.com'],
  'google' => ['google-squid.conf.example', 'oauth2.googleapis.com www.googleapis.com']
}.each do |name, (file, hosts)|
  rules = (root / 'infra/auth-mail' / file).read.lines.map(&:strip).reject { |s| s.empty? || s.start_with?('#') }
  expected = [
    'http_port PRIVATE_LISTENER_IP:3128',
    'acl identity_peer src IDENTITY_PEER_CIDR',
    "acl #{name}_api dstdomain -n #{hosts}",
    "acl #{name}_https port 443",
    'acl private_dst dst 0.0.0.0/8 10.0.0.0/8 100.64.0.0/10 172.16.0.0/12 192.168.0.0/16 198.18.0.0/15 224.0.0.0/4 240.0.0.0/4 fc00::/7 ff00::/8',
    'http_access deny !CONNECT',
    'http_access deny !identity_peer',
    "http_access deny !#{name}_api",
    "http_access deny !#{name}_https",
    'http_access deny to_localhost',
    'http_access deny to_linklocal',
    'http_access deny private_dst',
    "http_access allow identity_peer #{name}_api #{name}_https",
    'http_access deny all',
    'cache deny all',
    'access_log none'
  ]
  check(rules == expected, "#{name}: expected a dedicated exact Identity CONNECT policy")
end
puts 'Auth overlays: separate activation, realm, mounts, networks and both CONNECT policies OK (static only)'
