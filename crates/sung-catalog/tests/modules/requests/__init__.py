"""As much of `requests` as the helper touches."""


class Session:
    def request(self, *args, **kwargs):
        raise AssertionError("tests do not use the network")
