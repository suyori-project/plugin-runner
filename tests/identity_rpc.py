"""Verify the configured SCIM adapter over the runner port across restarts."""

import base64
import json
import urllib.error


class Identity:
    def __init__(self, runner):
        self.runner = runner
        self.state = runner.cache / "identity" / "scim.json"
        self.grant = (runner.mount / "scim_grant").read_text().strip()

    def call(self, method, path, status, value=None, *, authorized=True):
        body = {"method": method, "path": "/scim/v2" + path}
        if authorized:
            body["headers"] = {"Authorization": "Bearer " + self.grant}
        if value is not None:
            body["body"] = base64.b64encode(json.dumps(value).encode()).decode()
        result = self.runner.rpc(
            "identity_oidc", "HandleScim", body, "IdentityPluginService"
        )
        assert result["statusCode"] == status, (method, status, result["statusCode"])
        if status >= 400:
            assert not result.get("upsertedPrincipals")
            assert not result.get("deactivatedSubjects")
        if status == 204:
            assert not result.get("body")
            return None, result
        raw = base64.b64decode(result["body"]).decode()
        self.runner.check_redaction(raw)
        return json.loads(raw), result

    def provision(self):
        self.call("GET", "/Users", 401, authorized=False)
        user, result = self.call(
            "POST",
            "/Users",
            201,
            {
                "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
                "externalId": "directory-subject",
                "userName": "member",
                "active": True,
                "groups": [{"display": "operators"}],
            },
        )
        assert result["upsertedPrincipals"][0]["active"]
        assert not result["upsertedPrincipals"][0].get("groups")
        self.user = "/Users/" + user["id"]
        group, result = self.call(
            "POST",
            "/Groups",
            201,
            {
                "schemas": ["urn:ietf:params:scim:schemas:core:2.0:Group"],
                "displayName": "operators",
                "members": [{"value": user["id"]}],
            },
        )
        self.group = "/Groups/" + group["id"]
        assert result["upsertedPrincipals"][0]["groups"] == ["operators"]
        assert self.state.is_file()
        print(
            "Verified mounted SCIM authentication, activation and group assignment",
            flush=True,
        )

    def check_after_restart(self):
        user, _ = self.call("GET", self.user, 200)
        assert user["active"] and user["groups"][0]["display"] == "operators"
        _, result = self.call("DELETE", self.group, 204)
        assert not result["upsertedPrincipals"][0].get("groups")
        _, result = self.call(
            "PATCH",
            self.user,
            200,
            {
                "schemas": ["urn:ietf:params:scim:api:messages:2.0:PatchOp"],
                "Operations": [{"op": "replace", "path": "active", "value": False}],
            },
        )
        assert result["deactivatedSubjects"] == ["directory-subject"]
        assert not result["upsertedPrincipals"][0].get("active")
        saved = self.state.with_suffix(".saved")
        self.state.rename(saved)
        try:
            self.call("GET", self.user, 503)
            assert self.runner.health("identity_oidc") == "HEALTH_STATE_UNHEALTHY"
            try:
                self.runner.request("/plugins/identity_oidc/healthz")
            except urllib.error.HTTPError as exc:
                assert exc.code == 503
                self.runner.check_redaction(exc.read().decode())
            else:
                raise AssertionError(
                    "SCIM storage failure hidden by runner health probe"
                )
            assert self.runner.request("/healthz")["status"] == "ok"
        finally:
            saved.rename(self.state)
        assert self.runner.health("identity_oidc") == "HEALTH_STATE_HEALTHY"
        user, _ = self.call("GET", self.user, 200)
        assert not user["active"] and not user["groups"]
        _, result = self.call("DELETE", self.user, 204)
        assert result["deactivatedSubjects"] == ["directory-subject"]
        print(
            "Verified SCIM restore, membership removal, deactivation and storage recovery",
            flush=True,
        )

    def check_deletion(self):
        self.call("GET", self.user, 404)
        users, _ = self.call("GET", "/Users", 200)
        assert users["totalResults"] == 0
        print("Verified durable deletion after a second runner restart", flush=True)
