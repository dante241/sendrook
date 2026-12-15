# Auth of a request, folder or collection: kinds, fields, inherited auth and the OAuth 2.0 token.

auth-type = Type
auth-type-inherit = Inherit from parent
auth-type-none = No auth
auth-type-basic = Basic Auth
auth-type-bearer = Bearer Token
auth-type-api-key = API Key
auth-type-digest = Digest Auth
auth-type-oauth2 = OAuth 2.0
auth-type-aws-sigv4 = AWS Signature v4
auth-type-jwt = JWT Bearer
auth-type-oauth1 = OAuth 1.0a
auth-type-plugin = { $label } (Plugin)
auth-type-plugin-missing = { $plugin } · { $auth_type } (not installed)
auth-plugin-banner = { $state ->
    [missing] Plugin { $plugin } is not installed. Requests with this auth stop before sending.
   *[disabled] Plugin { $plugin } is not enabled. Requests with this auth stop before sending.
  }
auth-plugin-banner-open = Open Extensions
auth-optional = optional
auth-inherit = Inherit from parent
auth-inherit-from = Inherit from { $kind } “{ $name }”
auth-inherit-on = On: this request uses the auth set above it
auth-inherit-off = Off: this request has its own auth

auth-field-username = Username
auth-field-password = Password
auth-field-token = Token
auth-field-prefix = Prefix
auth-field-key = Key
auth-field-value = Value
auth-field-add-to = Add to
auth-field-algorithm = Algorithm
auth-field-qop = Quality of protection (qop)
auth-field-grant = Grant
auth-field-auth-url = Authorize URL
auth-field-device-url = Device authorization URL
auth-field-token-url = Token URL
auth-field-client-id = Client ID
auth-field-client-secret = Client secret
auth-field-scope = Scopes
auth-field-audience = Audience
auth-field-resource = Resource
auth-field-callback-url = Callback URL
auth-field-pkce = Use PKCE
auth-field-client-auth = Client authentication
auth-field-token-prefix = Token prefix
auth-field-auto-refresh = Refresh the token automatically
auth-field-extra-params = Extra token parameters
auth-field-access-key = Access key
auth-field-secret-key = Secret key
auth-field-session-token = Session token
auth-field-region = Region
auth-field-service = Service
auth-field-secret = Secret
auth-field-secret-base64 = Secret is Base64 encoded
auth-field-private-key = Private key (PEM)
auth-field-key-path = Private key file
auth-field-header-json = Header (JSON)
auth-field-payload-json = Payload (JSON)
auth-field-query-key = Query parameter name
auth-field-signature-method = Signature method
auth-field-consumer-key = Consumer key
auth-field-consumer-secret = Consumer secret
auth-field-token-secret = Token secret
auth-field-callback = Callback
auth-field-verifier = Verifier
auth-field-realm = Realm
auth-field-include-body-hash = Include body hash

auth-option-auto = Server's choice
auth-option-add-to-header = Header
auth-option-add-to-query = Query parameter
auth-option-add-to-body = Form body
auth-option-grant-client-credentials = Client credentials
auth-option-grant-authorization-code-pkce = Authorization code + PKCE
auth-option-grant-authorization-code = Authorization code
auth-option-grant-device-code = Device code
auth-option-grant-password = Password
auth-option-client-auth-basic = Basic Auth header
auth-option-client-auth-body = In the request body

# $type is an auth kind (auth-type-*), $kind is auth-owner-*, $name is the user's own name.
auth-inherited-from = Using { $type } from { $kind } { $name }
auth-inherited-none = No auth: no folder or collection above sets one
auth-owner-collection = collection
auth-owner-folder = folder
auth-inherited-open = Edit
auth-inherited-open-label = Edit the auth of { $name }

auth-oauth2-section = OAuth 2.0 token
auth-token-options = Token options
auth-oauth2-get-token = Get new token
auth-oauth2-cancel = Cancel sign-in
auth-oauth2-waiting = Waiting for sign-in…
auth-oauth2-no-token = No token yet
auth-oauth2-token-valid = Access token valid
auth-oauth2-token-expired = Access token expired
auth-oauth2-token-expires = Expires { $date }
auth-oauth2-token-expires-in = Expires in { $time }
auth-oauth2-token-expired-at = Expired { $date }
auth-oauth2-token-no-expiry = { $type } token, no expiry
auth-oauth2-refresh-auto = refreshes automatically { $seconds } s before
auth-oauth2-refresh-yes = refresh token kept
auth-oauth2-refresh-no = no refresh token
auth-oauth2-clear = Clear
auth-secret-keychain-mac = Secret · macOS Keychain
auth-secret-keychain = Secret · system keychain
auth-oauth2-callback-ok = Sign-in complete. You can close this window and return to Sendrook.
auth-oauth2-callback-failed = Sign-in failed. Return to Sendrook and try again.

auth-device-title = Sign in on the provider's page
auth-device-instructions = Open the page below and enter this code:
auth-device-code-label = Sign-in code
auth-device-open = Open page
auth-device-cancel = Cancel
